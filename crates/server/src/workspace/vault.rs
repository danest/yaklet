//! A workspace's vault: secrets its agents use, such as an API token for
//! the company's Cloudflare account, kept encrypted.
//!
//! Each value is sealed with AES-256-GCM, under a key made from the
//! server's `VAULT_KEY` secret and the workspace's id, with a fresh nonce
//! each time and its name bound to it. Everyone in the workspace sees
//! what's in the vault, never a value; its owners and admins change it.
//! The app of an agent's owner gets the values that agent may use as it
//! starts it: those named for it, and, for the agents of owners and
//! admins, those for every such agent.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use sha2::{Digest, Sha256};
use yaklet_protocol::api::{
    AgentSecrets, MAX_SECRET_NOTE_CHARS, MAX_SECRETS, Secret, SecretFor, SecretValue, SetSecret,
    secret_name_problem, secret_value_problem,
};

use super::*;

/// The key a development server seals with, when it has none of its own.
use crate::DEVELOPMENT_VAULT_KEY as DEVELOPMENT_KEY;
/// What a sealed value starts with: which key sealed it, so the key can
/// change one day.
const SEALED_WITH: &str = "v1:";

#[derive(Deserialize)]
struct SecretRow {
    name: String,
    sealed: String,
    note: String,
    /// A JSON array of agent ids, or null for the agents of owners and
    /// admins.
    agents: Option<String>,
    updated_by: String,
    updated_at_ms: i64,
    value_set_at_ms: Option<i64>,
    used_by: Option<String>,
    used_at_ms: Option<i64>,
}

impl SecretRow {
    /// The agents named for it, or `None` for the agents of owners and
    /// admins. A list that can't be read names none.
    fn agents(&self) -> Option<Vec<String>> {
        self.agents
            .as_deref()
            .map(|agents| serde_json::from_str(agents).unwrap_or_default())
    }

    /// Whether `agent_id` may use it, its owner managing the workspace or
    /// not.
    fn allows(&self, agent_id: &str, owner_manages: bool) -> bool {
        match self.agents() {
            Some(agents) => agents.iter().any(|id| id == agent_id),
            None => owner_manages,
        }
    }

    fn value_set_at_ms(&self) -> i64 {
        self.value_set_at_ms.unwrap_or(self.updated_at_ms)
    }

    fn listed(self, damaged: bool) -> Secret {
        Secret {
            agents: self.agents(),
            value_set_at_ms: self.value_set_at_ms(),
            name: self.name,
            note: self.note,
            updated_by: self.updated_by,
            updated_at_ms: self.updated_at_ms,
            used_by: self.used_by,
            used_at_ms: self.used_at_ms,
            damaged,
        }
    }
}

const SECRET_COLUMNS: &str = "name, sealed, note, agents, updated_by, updated_at_ms, \
     value_set_at_ms, used_by, used_at_ms";

impl Workspace {
    /// What's in the vault, by name: anyone in the workspace may see.
    pub(super) fn secrets(&self) -> Api<Vec<Secret>> {
        // Without a key, nothing can be said to be damaged.
        let cipher = self.vault_cipher().ok();
        Ok(self
            .secret_rows()?
            .into_iter()
            .map(|row| {
                let damaged = cipher
                    .as_ref()
                    .is_some_and(|cipher| open(cipher, &row.name, &row.sealed).is_err());
                row.listed(damaged)
            })
            .collect())
    }

    fn secret_rows(&self) -> Api<Vec<SecretRow>> {
        Ok(self
            .sql
            .exec(
                &format!("SELECT {SECRET_COLUMNS} FROM vault ORDER BY name"),
                None,
            )?
            .to_array()?)
    }

    /// Adds a secret or changes one, for an owner or admin, and tells
    /// everyone connected what's in the vault now.
    pub(super) fn set_secret(&self, caller: &Identity, name: &str, set: SetSecret) -> Api<Secret> {
        if !caller.role.unwrap_or_default().manages_people() {
            return fail(403, "Only owners and admins can change the vault.");
        }
        if let Some(problem) = secret_name_problem(name) {
            return fail(400, problem);
        }
        let existing: Option<SecretRow> = self
            .sql
            .exec(
                &format!("SELECT {SECRET_COLUMNS} FROM vault WHERE name = ?"),
                vec![name.into()],
            )?
            .to_array()?
            .pop();
        if set.only_new && existing.is_some() {
            return fail(
                409,
                &format!("There's a secret called {name} already: replace it instead."),
            );
        }
        let note = match set.note {
            Some(note) => visible(&note)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            None => existing
                .as_ref()
                .map(|row| row.note.clone())
                .unwrap_or_default(),
        };
        if note.chars().count() > MAX_SECRET_NOTE_CHARS {
            return fail(
                400,
                &format!("A note can be up to {MAX_SECRET_NOTE_CHARS} characters."),
            );
        }
        // Agents gone since are left out.
        let agents = match set.agents {
            Some(SecretFor::Agents(wanted)) => {
                let live: HashSet<String> = self
                    .people()?
                    .into_iter()
                    .filter(|person| person.agent.is_some() && !person.removed)
                    .map(|person| person.user_id)
                    .collect();
                let mut agents: Vec<String> = Vec::new();
                for id in wanted {
                    if live.contains(&id) && !agents.contains(&id) {
                        agents.push(id);
                    }
                }
                Some(
                    serde_json::to_string(&agents)
                        .map_err(|error| Failure(500, error.to_string()))?,
                )
            }
            Some(SecretFor::Admins) => None,
            None => existing.as_ref().and_then(|row| row.agents.clone()),
        };
        let sealed = match set.value {
            Some(value) => {
                if let Some(problem) = secret_value_problem(&value) {
                    return fail(400, &problem);
                }
                Some(self.seal(name, &value)?)
            }
            None if existing.is_some() => None,
            None => return fail(400, "A new secret needs a value."),
        };
        if existing.is_none()
            && self.count("SELECT COUNT(*) AS n FROM vault", vec![])? >= MAX_SECRETS as i64
        {
            return fail(
                400,
                &format!("The vault holds up to {MAX_SECRETS} secrets."),
            );
        }
        let now = now_ms();
        match sealed {
            // A new value: whoever used the old one hasn't used this.
            Some(sealed) => self.sql.exec(
                "INSERT INTO vault (name, sealed, note, agents, updated_by, updated_at_ms,
                     value_set_at_ms)
                 VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (name) DO UPDATE SET sealed = excluded.sealed,
                     note = excluded.note, agents = excluded.agents,
                     updated_by = excluded.updated_by, updated_at_ms = excluded.updated_at_ms,
                     value_set_at_ms = excluded.value_set_at_ms,
                     used_by = NULL, used_at_ms = NULL",
                vec![
                    name.into(),
                    sealed.into(),
                    note.into(),
                    agents.into(),
                    caller.user_id.clone().into(),
                    now.into(),
                    now.into(),
                ],
            )?,
            None => self.sql.exec(
                "UPDATE vault SET note = ?, agents = ?, updated_by = ?, updated_at_ms = ?,
                     value_set_at_ms = COALESCE(value_set_at_ms, updated_at_ms)
                 WHERE name = ?",
                vec![
                    note.into(),
                    agents.into(),
                    caller.user_id.clone().into(),
                    now.into(),
                    name.into(),
                ],
            )?,
        };
        self.tell_vault()?;
        self.secrets()?
            .into_iter()
            .find(|secret| secret.name == name)
            .map_or_else(|| fail(500, "The secret wasn’t saved."), Ok)
    }

    /// Takes a secret out of the vault, for an owner or admin.
    pub(super) fn remove_secret(&self, caller: &Identity, name: &str) -> Api<()> {
        if !caller.role.unwrap_or_default().manages_people() {
            return fail(403, "Only owners and admins can change the vault.");
        }
        if self.count(
            "SELECT COUNT(*) AS n FROM vault WHERE name = ?",
            vec![name.into()],
        )? == 0
        {
            return fail(404, "No such secret.");
        }
        self.sql
            .exec("DELETE FROM vault WHERE name = ?", vec![name.into()])?;
        self.tell_vault()
    }

    /// The secrets an agent of `caller`'s may use, with their values, for
    /// their app to start it with; each notes the use. One that can't be
    /// opened is left out.
    pub(super) fn secrets_for(&self, caller: &Identity, agent_id: &str) -> Api<AgentSecrets> {
        self.agents_on()?;
        self.own_agent(caller, agent_id)?;
        let manages = caller.role.unwrap_or_default().manages_people();
        let cipher = self.vault_cipher()?;
        let now = now_ms();
        let mut secrets = Vec::new();
        for row in self.secret_rows()? {
            if !row.allows(agent_id, manages) {
                continue;
            }
            let value = match open(&cipher, &row.name, &row.sealed) {
                Ok(value) => value,
                Err(Failure(_, why)) => {
                    console_error!("the vault's {}: {why}", row.name);
                    continue;
                }
            };
            secrets.push(SecretValue {
                value,
                set_at_ms: row.value_set_at_ms(),
                name: row.name.clone(),
            });
            self.sql.exec(
                "UPDATE vault SET used_by = ?, used_at_ms = ? WHERE name = ?",
                vec![agent_id.into(), now.into(), row.name.into()],
            )?;
        }
        Ok(AgentSecrets { secrets })
    }

    /// A secret's value, for the server's own use, if the vault has it.
    pub(super) fn secret_value(&self, name: &str) -> Api<Option<String>> {
        let row: Option<SecretRow> = self
            .sql
            .exec(
                &format!("SELECT {SECRET_COLUMNS} FROM vault WHERE name = ?"),
                vec![name.into()],
            )?
            .to_array()?
            .pop();
        match row {
            Some(row) => Ok(Some(open(&self.vault_cipher()?, &row.name, &row.sealed)?)),
            None => Ok(None),
        }
    }

    /// Tells everyone connected what's in the vault now. The sites are read
    /// again next time, as the token may have changed.
    fn tell_vault(&self) -> Api<()> {
        self.forget_sites();
        let frame = ServerMsg::Vault {
            secrets: self.secrets()?,
        }
        .to_json();
        // Not to guests, who have no part in it.
        for (socket, _) in self.member_sockets() {
            let _ = socket.send_with_str(&frame);
        }
        Ok(())
    }

    /// The cipher for this workspace's vault: its key made from the
    /// server's `VAULT_KEY` and the workspace's id.
    pub(super) fn vault_cipher(&self) -> Api<Aes256Gcm> {
        let secret = match self.env.secret("VAULT_KEY") {
            Ok(secret) => secret.to_string(),
            Err(_) if self.trace => DEVELOPMENT_KEY.to_string(),
            Err(_) => {
                return fail(
                    503,
                    "This server has no vault yet: whoever runs it sets its VAULT_KEY secret.",
                );
            }
        };
        // Never a key shared by workspaces.
        let Some(workspace) = self.workspace_name()?.filter(|name| !name.is_empty()) else {
            return fail(500, "This workspace can't tell its own id.");
        };
        let key = Sha256::new()
            .chain_update(b"yaklet vault\0")
            .chain_update(secret.as_bytes())
            .chain_update(b"\0")
            .chain_update(workspace.as_bytes())
            .finalize();
        Aes256Gcm::new_from_slice(&key).map_err(|error| Failure(500, error.to_string()))
    }

    /// `value`, the secret `name`'s, encrypted: which key, then as hex a
    /// fresh nonce and the ciphertext, bound to its name.
    pub(super) fn seal(&self, name: &str, value: &str) -> Api<String> {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|error| Failure(500, error.to_string()))?;
        let sealed = self
            .vault_cipher()?
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: value.as_bytes(),
                    aad: name.as_bytes(),
                },
            )
            .map_err(|_| Failure(500, "The secret couldn’t be sealed.".to_string()))?;
        Ok(format!(
            "{SEALED_WITH}{}",
            hex(&[nonce.as_slice(), &sealed].concat())
        ))
    }
}

/// The secret `name`'s value, from what [`Workspace::seal`] made of it.
pub(super) fn open(cipher: &Aes256Gcm, name: &str, sealed: &str) -> Api<String> {
    let damaged = || Failure(500, "A secret is damaged.".to_string());
    let bytes = sealed
        .strip_prefix(SEALED_WITH)
        .and_then(unhex)
        .ok_or_else(damaged)?;
    if bytes.len() < 12 {
        return Err(damaged());
    }
    let (nonce, sealed) = bytes.split_at(12);
    let value = cipher
        .decrypt(
            nonce.try_into().map_err(|_| damaged())?,
            Payload {
                msg: sealed,
                aad: name.as_bytes(),
            },
        )
        .map_err(|_| {
            Failure(
                500,
                "A secret can’t be opened: the server's VAULT_KEY may have changed.".to_string(),
            )
        })?;
    String::from_utf8(value).map_err(|_| damaged())
}

/// Bytes from hex, unless it isn't.
fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_secrets_open_only_with_the_right_key_and_name() {
        // A fixed AES-256-GCM fixture generated independently with OpenSSL.
        // v1 stores a 12-byte nonce, ciphertext and 16-byte tag, in hex.
        let sealed =
            "v1:0707070707070707070707074761d5977e0e86a962718367f72d01b4aeb3586f9551f49d8e345163";
        let cipher = Aes256Gcm::new_from_slice(&[4; 32]).unwrap();
        let other = Aes256Gcm::new_from_slice(&[5; 32]).unwrap();
        assert_eq!(
            open(&cipher, "SAMPLE", sealed).ok().as_deref(),
            Some("sample value")
        );
        assert!(open(&other, "SAMPLE", sealed).is_err());
        assert!(open(&cipher, "OTHER", sealed).is_err());
        for end in 0..sealed.len() {
            assert!(open(&cipher, "SAMPLE", &sealed[..end]).is_err());
        }
        assert!(open(&cipher, "SAMPLE", &sealed.replace("4761", "4762")).is_err());
    }

    #[test]
    fn hex_comes_back() {
        assert_eq!(unhex(&hex(&[0, 15, 255])), Some(vec![0, 15, 255]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }
}
