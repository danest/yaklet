//! Guests: people in a workspace who see only the channels they're added
//! to, as Slack's guests do. The directory says who's a guest, with every
//! request and in its news; this keeps them to it.
//!
//! - **Channels:** a guest sees the private channels and direct messages
//!   they're in, as anyone does, and of the public channels only those
//!   they're added to, in `guest_channels`. Never #general.
//! - **People:** a guest sees only the people in their channels.
//! - **Doing:** a guest can't make channels, add people to them, have
//!   agents, or reach the vault or Sites. Only owners and admins add a
//!   guest to a channel, and a single-channel guest is in one only.

use std::collections::{HashMap, HashSet};

use yaklet_protocol::api::GuestAccess;

use super::*;

/// Who's a guest, and the public channels each is in. Everyone else sees
/// every public channel.
pub(super) struct Guests(HashMap<String, HashSet<String>>);

impl Guests {
    pub(super) fn is_guest(&self, user_id: &str) -> bool {
        self.0.contains_key(user_id)
    }

    /// Whether `user_id` can see `channel`.
    pub(super) fn sees(&self, channel: &Channel, user_id: &str) -> bool {
        match (channel.kind, self.0.get(user_id)) {
            (ChannelKind::Public, Some(channels)) => channels.contains(&channel.id),
            _ => channel.visible_to(user_id),
        }
    }
}

#[derive(Deserialize)]
struct GuestChannelRow {
    user_id: String,
    channel_id: Option<String>,
}

#[derive(Deserialize)]
struct GuestRow {
    guest: Option<String>,
}

#[derive(Deserialize)]
struct UserRow {
    user_id: String,
}

impl Workspace {
    /// Everyone who's a guest, with their public channels.
    pub(super) fn guests(&self) -> Api<Guests> {
        let rows: Vec<GuestChannelRow> = self
            .sql
            .exec(
                "SELECT p.user_id, g.channel_id FROM people p
                 LEFT JOIN guest_channels g ON g.user_id = p.user_id
                 WHERE p.guest IS NOT NULL",
                None,
            )?
            .to_array()?;
        let mut guests: HashMap<String, HashSet<String>> = HashMap::new();
        for row in rows {
            let channels = guests.entry(row.user_id).or_default();
            channels.extend(row.channel_id);
        }
        Ok(Guests(guests))
    }

    /// What a guest may reach, or `None` for anyone else.
    pub(super) fn guest_access(&self, user_id: &str) -> Api<Option<GuestAccess>> {
        Ok(self
            .sql
            .exec(
                "SELECT guest FROM people WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array::<GuestRow>()?
            .pop()
            .and_then(|row| row.guest)
            .map(|guest| serde_json::from_str(&guest).unwrap_or_default()))
    }

    pub(super) fn is_guest(&self, user_id: &str) -> Api<bool> {
        Ok(self.guest_access(user_id)?.is_some())
    }

    /// Whether `user_id` can see `channel`: as [`Channel::visible_to`],
    /// except that a guest sees only the public channels they're in.
    pub(super) fn sees(&self, channel: &Channel, user_id: &str) -> Api<bool> {
        if channel.kind != ChannelKind::Public || !self.is_guest(user_id)? {
            return Ok(channel.visible_to(user_id));
        }
        Ok(self.count(
            "SELECT COUNT(*) AS n FROM guest_channels WHERE user_id = ? AND channel_id = ?",
            vec![user_id.into(), channel.id.clone().into()],
        )? > 0)
    }

    /// The SQL saying which public channels `?1` sees, of `channels c`.
    pub(super) fn public_seen(&self, user_id: &str) -> Api<&'static str> {
        Ok(if self.is_guest(user_id)? {
            "(c.kind = 'public'
              AND c.id IN (SELECT channel_id FROM guest_channels WHERE user_id = ?1))"
        } else {
            "c.kind = 'public'"
        })
    }

    /// Records what the directory says: that someone's a guest, with what
    /// they may reach, or that they aren't. Someone made a full member
    /// leaves their guest channels behind, as they see every public
    /// channel now, and their sockets close, so their app reconnects and
    /// finds everything else; so do a new guest's, if they had any.
    pub(super) fn set_guest(&self, user_id: &str, access: Option<&GuestAccess>) -> Api<()> {
        let before = self.is_guest(user_id)?;
        let json = access
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| Failure(500, error.to_string()))?;
        let changed = self.guest_access(user_id)?.as_ref() != access;
        if !changed {
            return Ok(());
        }
        self.sql.exec(
            "UPDATE people SET guest = ? WHERE user_id = ?",
            vec![json.into(), user_id.into()],
        )?;
        if before != access.is_some() {
            if before {
                self.forget_guest_channels(user_id)?;
            }
            for (socket, _) in self.live(self.state.get_websockets_with_tag(user_id)) {
                let _ = socket.close(Some(4000), Some("guest access changed"));
            }
        }
        self.tell_about(user_id)
    }

    /// As [`Self::set_guest`], from who's calling: the directory says with
    /// every request whether they're a guest, though not what they may
    /// reach, which its news says.
    pub(super) fn note_guest(&self, user_id: &str, guest: bool) -> Api<()> {
        match (guest, self.is_guest(user_id)?) {
            (true, false) => self.set_guest(user_id, Some(&GuestAccess::default())),
            (false, true) => self.set_guest(user_id, None),
            _ => Ok(()),
        }
    }

    /// Whether `caller`, a guest, is kept from what they asked: making
    /// channels, agents, the vault, Sites, and exports.
    pub(super) fn guest_refused(&self, caller: &Identity, route: &[&str]) -> bool {
        if !caller.guest {
            return false;
        }
        matches!(
            route,
            ["agents", ..] | ["vault", ..] | ["sites", ..] | ["export", ..]
        )
    }

    /// Puts a guest who just joined into the channels they were invited
    /// into: those whoever invited them could see, which a guest may be in.
    pub(super) fn welcome_guest(
        &self,
        user_id: &str,
        channel_ids: &[String],
        invited_by: Option<&str>,
    ) -> Api<()> {
        let Some(access) = self.guest_access(user_id)? else {
            return Ok(());
        };
        let Some(inviter) = invited_by else {
            return Ok(());
        };
        let wanted = if access.single_channel {
            1
        } else {
            channel_ids.len()
        };
        let mut added = 0;
        for id in channel_ids {
            if added >= wanted {
                break;
            }
            let Ok(channel) = self.channel(id) else {
                continue;
            };
            if channel.kind == ChannelKind::Direct
                || channel.is_general()
                || channel.archived
                || !self.sees(&channel, inviter)?
            {
                continue;
            }
            self.let_guest_in(user_id, &channel)?;
            added += 1;
        }
        Ok(())
    }

    /// Adds `user_id`, a guest, to `channel`, for an owner or admin.
    pub(super) fn add_guest(
        &self,
        caller: &Identity,
        channel: &Channel,
        user_id: &str,
    ) -> Api<Channel> {
        if !caller.role.unwrap_or_default().manages_people() {
            return fail(403, "Only owners and admins can add guests to channels.");
        }
        if channel.is_general() {
            return fail(400, "Guests can’t be in #general.");
        }
        if self.sees(channel, user_id)? {
            return self.channel(&channel.id);
        }
        let access = self.guest_access(user_id)?.unwrap_or_default();
        if access.single_channel && self.guest_channel_count(user_id)? > 0 {
            return fail(
                409,
                "A single-channel guest is in one channel only. Make them a \
                 multi-channel guest or a member first.",
            );
        }
        self.let_guest_in(user_id, channel)?;
        self.channel(&channel.id)
    }

    /// Lets a guest into a channel, and tells them, and everyone in it if
    /// it's private.
    fn let_guest_in(&self, user_id: &str, channel: &Channel) -> Api<()> {
        let seen_before = self.seen_by_guest(user_id)?;
        if channel.kind == ChannelKind::Public {
            self.sql.exec(
                "INSERT OR IGNORE INTO guest_channels (user_id, channel_id) VALUES (?, ?)",
                vec![user_id.into(), channel.id.clone().into()],
            )?;
        } else {
            self.add_member(&channel.id, user_id)?;
        }
        // What was said before them counts as read, as for anyone added.
        let newest = self.count(
            "SELECT COALESCE(MAX(id), 0) AS n FROM messages WHERE channel_id = ?",
            vec![channel.id.clone().into()],
        )?;
        self.save_read(user_id, &channel.id, newest)?;
        // Everyone there hears who's in it now, the guest too.
        let channel = self.channel(&channel.id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        // The people there they hadn't met.
        let people = self.people()?;
        let seen_now = self.seen_by_guest(user_id)?;
        for person in people
            .iter()
            .filter(|person| seen_now.contains(&person.user_id))
            .filter(|person| !seen_before.contains(&person.user_id))
        {
            self.send_to_person(user_id, &ServerMsg::Person(person.clone()).to_json());
        }
        Ok(())
    }

    /// Takes a guest out of a public channel, for an owner or admin, or
    /// whoever made it.
    pub(super) fn take_guest_out(
        &self,
        caller: &Identity,
        channel: &Channel,
        user_id: &str,
    ) -> Api<()> {
        if !channel.may_manage(&caller.user_id, caller.role.unwrap_or_default()) {
            return fail(
                403,
                &format!(
                    "Only whoever made #{}, or an owner or admin, can do that.",
                    channel.name
                ),
            );
        }
        self.sql.exec(
            "DELETE FROM guest_channels WHERE user_id = ? AND channel_id = ?",
            vec![user_id.into(), channel.id.clone().into()],
        )?;
        let frame = ServerMsg::ChannelGone {
            channel_id: channel.id.clone(),
        }
        .to_json();
        self.send_to_person(user_id, &frame);
        let channel = self.channel(&channel.id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        Ok(())
    }

    /// Takes someone out of every public channel they were in as a guest,
    /// as they're removed or made a member, telling those in each.
    pub(super) fn forget_guest_channels(&self, user_id: &str) -> Api<()> {
        #[derive(Deserialize)]
        struct ChannelIdRow {
            channel_id: String,
        }
        let rows: Vec<ChannelIdRow> = self
            .sql
            .exec(
                "SELECT channel_id FROM guest_channels WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array()?;
        self.sql.exec(
            "DELETE FROM guest_channels WHERE user_id = ?",
            vec![user_id.into()],
        )?;
        for row in rows {
            if let Ok(channel) = self.channel(&row.channel_id) {
                self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
            }
        }
        Ok(())
    }

    /// How many channels a guest is in, other than direct messages.
    fn guest_channel_count(&self, user_id: &str) -> Api<i64> {
        self.count(
            "SELECT (SELECT COUNT(*) FROM guest_channels WHERE user_id = ?1)
                  + (SELECT COUNT(*) FROM channel_members m JOIN channels c ON c.id = m.channel_id
                     WHERE m.user_id = ?1 AND c.kind = 'private') AS n",
            vec![user_id.into()],
        )
    }

    /// Everyone `user_id`, a guest, can see: themselves, everyone in their
    /// private channels and direct messages, and if they're in a public
    /// channel, every member and the guests in the same ones.
    pub(super) fn seen_by_guest(&self, user_id: &str) -> Api<HashSet<String>> {
        let rows: Vec<UserRow> = self
            .sql
            .exec(
                "SELECT ?1 AS user_id
                 UNION SELECT m.user_id FROM channel_members m
                     WHERE m.channel_id IN
                         (SELECT channel_id FROM channel_members WHERE user_id = ?1)
                 UNION SELECT p.user_id FROM people p
                     WHERE p.guest IS NULL
                       AND EXISTS (SELECT 1 FROM guest_channels WHERE user_id = ?1)
                 UNION SELECT g.user_id FROM guest_channels g
                     WHERE g.channel_id IN
                         (SELECT channel_id FROM guest_channels WHERE user_id = ?1)",
                vec![user_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(|row| row.user_id).collect())
    }

    /// The people `user_id` can see: everyone, or for a guest, those in
    /// their channels.
    pub(super) fn people_for(&self, user_id: &str) -> Api<Vec<Person>> {
        let people = self.people()?;
        if !self.is_guest(user_id)? {
            return Ok(people);
        }
        let seen = self.seen_by_guest(user_id)?;
        Ok(people
            .into_iter()
            .filter(|person| seen.contains(&person.user_id))
            .collect())
    }

    /// Of `sockets`, those that may hear about `about`: everyone's, but a
    /// guest's only if they can see that person.
    pub(super) fn sockets_seeing(
        &self,
        sockets: Vec<(WebSocket, Option<Identity>)>,
        about: &str,
    ) -> Vec<(WebSocket, Option<Identity>)> {
        let Ok(guests) = self.guests() else {
            return sockets;
        };
        let mut seen: HashMap<String, bool> = HashMap::new();
        sockets
            .into_iter()
            .filter(|(_, identity)| {
                let Some(identity) = identity else {
                    return true;
                };
                if !guests.is_guest(&identity.user_id) {
                    return true;
                }
                *seen.entry(identity.user_id.clone()).or_insert_with(|| {
                    self.seen_by_guest(&identity.user_id)
                        .is_ok_and(|seen| seen.contains(about))
                })
            })
            .collect()
    }

    /// Who may DM whom: a guest only people they can see.
    pub(super) fn guest_may_message(&self, caller: &str, people: &[&str]) -> Api<()> {
        if !self.is_guest(caller)? {
            return Ok(());
        }
        let seen = self.seen_by_guest(caller)?;
        if people.iter().all(|id| seen.contains(*id)) {
            Ok(())
        } else {
            fail(404, "That person isn’t in this workspace.")
        }
    }
}
