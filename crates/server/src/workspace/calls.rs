use super::*;
use serde_json::json;
// Ephemeral rendezvous only. No SDP, microphone or screen content in history.
#[derive(Deserialize)]
pub(super) struct Signal {
    channel: String,
    action: String,
    id: Option<String>,
    sdp: Option<String>,
}
struct Seat {
    user: String,
    id: String,
    seen: i64,
}
pub(super) struct Call {
    first: Seat,
    second: Option<Seat>,
    offer: Option<String>,
    answer: Option<String>,
}
impl Workspace {
    pub(super) fn call_signals(&self, c: &Identity, q: Signal) -> Api<Response> {
        let user = &c.user_id;
        let room = self.writable_channel(&q.channel, user)?;
        if room.kind != ChannelKind::Direct
            || room.member_ids.len() != 2
            || c.guest
            || self.removed_from_direct(&room, user)?.is_some()
        {
            return fail(403, "Choose a one-to-one DM with a current member.");
        }
        let now = now_ms();
        let mut calls = self.calls.borrow_mut();
        calls.retain(|_, call| {
            call.first.seen > now - 25000
                && call.second.as_ref().is_none_or(|s| s.seen > now - 25000)
        });
        if q.action == "status" {
            return json(&json!({"active":calls.contains_key(&q.channel)}));
        }
        let Some(id) = q.id.filter(|v| v.len() == 36) else {
            return fail(400, "Missing call ID.");
        };
        let seat = || Seat {
            user: user.clone(),
            id: id.clone(),
            seen: now,
        };
        if q.action == "join" {
            let call = calls.entry(q.channel).or_insert_with(|| Call {
                first: seat(),
                second: None,
                offer: None,
                answer: None,
            });
            let first = call.first.user == *user;
            let participant = if first {
                &call.first
            } else {
                call.second.get_or_insert_with(seat)
            };
            if participant.id != id {
                return fail(409, "Already joined from another tab.");
            }
            let ice = self
                .env
                .secret("CALL_ICE_SERVERS")
                .ok()
                .and_then(|v| serde_json::from_str::<serde_json::Value>(&v.to_string()).ok())
                .unwrap_or(json!([]));
            return json(&json!({"offerer":first,"ice":ice}));
        }
        let Some(call) = calls.get_mut(&q.channel) else {
            return fail(410, "Call ended.");
        };
        let first = call.first.user == *user;
        let Some(participant) = (if first {
            Some(&mut call.first)
        } else {
            call.second.as_mut()
        }) else {
            return fail(403, "Join the call first.");
        };
        if participant.id != id {
            return fail(403, "Wrong call.");
        }
        participant.seen = now;
        match q.action.as_str() {
            "leave" => {
                calls.remove(&q.channel);
                return json(&true);
            }
            "sync" => {
                if let Some(sdp) = q.sdp {
                    if sdp.len() > 48000 || !sdp.starts_with("v=0") {
                        return fail(400, "Invalid session description.");
                    }
                    if first {
                        call.offer = Some(sdp)
                    } else {
                        call.answer = Some(sdp)
                    }
                }
                json(&json!({"sdp":if first{&call.answer}else{&call.offer}}))
            }
            _ => fail(400, "Unknown call action."),
        }
    }
}
