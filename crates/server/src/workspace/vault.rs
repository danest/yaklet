//! A workspace's vault: secrets its agents use, such as an API token for
//! the company's Cloudflare account, kept encrypted.
//!
//! Each value is sealed with AES-256-GCM, under a key made from the
//! server's `VAULT_KEY` secret and the workspace's id, with a fresh nonce
//! each time. Everyone in the workspace sees what's in the vault, never a
//! value; its owners and admins change it; and an agent's owner gets the
//! values their agent may use as their app starts it.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use sha2::{Digest, Sha256};
use yaklet_protocol::api::{
    AgentSecrets, MAX_SECRET_BYTES, MAX_SECRET_NOTE_CHARS, MAX_SECRETS, Secret, SecretValue,
    SetSecret, is_secret_name,
};

use super::*;

/// The key a development server seals with, when it has none of its own.
const DEVELOPMENT_KEY: &str = "yaklet development vault";

#[derive(Deserialize)]
struct SecretRow {
    name: String,
    sealed: String,
    note: String,
    /// A JSON array of agent ids, or null for every agent.
    agents: Option<String>,
    updated_by: String,
    updated_at_ms: i64,
    used_by: Option<String>,
    used_at_ms: Option<i64>,
}

impl SecretRow {
    fn agents(&self) -> Option<Vec<String>> {
        self.agents
            .as_deref()
            .and_then(|agents| serde_json::from_str(agents).ok())
    }

    fn allows(&self, agent_id: &str) -> bool {
        self.agents()
            .is_none_or(|agents| agents.iter().any(|id| id == agent_id))
    }
}

impl From<SecretRow> for Secret {
    fn from(row: SecretRow) -> Self {
        Secret {
            agents: row.agents(),
            name: row.name,
            note: row.note,
            updated_by: row.updated_by,
            updated_at_ms: row.updated_at_ms,
            used_by: row.used_by,
            used_at_ms: row.used_at_ms,
        }
    }
}

const SECRET_COLUMNS: &str =
    "name, sealed, note, agents, updated_by, updated_at_ms, used_by, used_at_ms";

impl Workspace {
    /// What's in the vault, by name: anyone in the workspace may see.
    pub(super) fn secrets(&self) -> Api<Vec<Secret>> {
        Ok(self.secret_rows()?.into_iter().map(Secret::from).collect())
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
        if !is_secret_name(name) {
            return fail(
                400,
                "A secret's name is capitals, digits and underscores, as CLOUDFLARE_API_TOKEN.",
            );
        }
        let note = visible(&set.note)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if note.chars().count() > MAX_SECRET_NOTE_CHARS {
            return fail(
                400,
                &format!("A note can be up to {MAX_SECRET_NOTE_CHARS} characters."),
            );
        }
        // Agents gone since are left out.
        let agents = match set.agents {
            Some(wanted) => {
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
            None => None,
        };
        let existing = self.count(
            "SELECT COUNT(*) AS n FROM vault WHERE name = ?",
            vec![name.into()],
        )? > 0;
        let sealed = match set.value {
            Some(value) => {
                if value.is_empty() {
                    return fail(400, "A secret needs a value.");
                }
                if value.len() > MAX_SECRET_BYTES {
                    return fail(
                        400,
                        &format!("A secret can be up to {} KB.", MAX_SECRET_BYTES / 1024),
                    );
                }
                Some(self.seal(&value)?)
            }
            None if existing => None,
            None => return fail(400, "A new secret needs a value."),
        };
        if !existing && self.count("SELECT COUNT(*) AS n FROM vault", vec![])? >= MAX_SECRETS as i64
        {
            return fail(
                400,
                &format!("The vault holds up to {MAX_SECRETS} secrets."),
            );
        }
        let now = now_ms();
        match sealed {
            Some(sealed) => self.sql.exec(
                "INSERT INTO vault (name, sealed, note, agents, updated_by, updated_at_ms)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (name) DO UPDATE SET sealed = excluded.sealed,
                     note = excluded.note, agents = excluded.agents,
                     updated_by = excluded.updated_by, updated_at_ms = excluded.updated_at_ms",
                vec![
                    name.into(),
                    sealed.into(),
                    note.into(),
                    agents.into(),
                    caller.user_id.clone().into(),
                    now.into(),
                ],
            )?,
            None => self.sql.exec(
                "UPDATE vault SET note = ?, agents = ?, updated_by = ?, updated_at_ms = ?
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
        self.sql
            .exec("DELETE FROM vault WHERE name = ?", vec![name.into()])?;
        self.tell_vault()
    }

    /// The secrets an agent of `caller`'s may use, with their values, for
    /// their app to start it with; each notes the use.
    pub(super) fn secrets_for(&self, caller: &Identity, agent_id: &str) -> Api<AgentSecrets> {
        self.own_agent(caller, agent_id)?;
        let now = now_ms();
        let mut secrets = Vec::new();
        for row in self.secret_rows()? {
            if !row.allows(agent_id) {
                continue;
            }
            secrets.push(SecretValue {
                value: self.unseal(&row.sealed)?,
                name: row.name.clone(),
            });
            self.sql.exec(
                "UPDATE vault SET used_by = ?, used_at_ms = ? WHERE name = ?",
                vec![agent_id.into(), now.into(), row.name.into()],
            )?;
        }
        Ok(AgentSecrets { secrets })
    }

    /// Tells everyone connected what's in the vault now.
    fn tell_vault(&self) -> Api<()> {
        let frame = ServerMsg::Vault {
            secrets: self.secrets()?,
        }
        .to_json();
        for (socket, _) in self.live(self.state.get_websockets()) {
            let _ = socket.send_with_str(&frame);
        }
        Ok(())
    }

    /// The cipher for this workspace's vault: its key made from the
    /// server's `VAULT_KEY` and the workspace's id.
    fn vault_cipher(&self) -> Api<Aes256Gcm> {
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
        let workspace = self.state.id().name().unwrap_or_default();
        let key = Sha256::new()
            .chain_update(b"yaklet vault\0")
            .chain_update(secret.as_bytes())
            .chain_update(b"\0")
            .chain_update(workspace.as_bytes())
            .finalize();
        Aes256Gcm::new_from_slice(&key).map_err(|error| Failure(500, error.to_string()))
    }

    /// `value` encrypted, as hex: a fresh nonce, then the ciphertext.
    fn seal(&self, value: &str) -> Api<String> {
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut nonce).map_err(|error| Failure(500, error.to_string()))?;
        let sealed = self
            .vault_cipher()?
            .encrypt(Nonce::from_slice(&nonce), value.as_bytes())
            .map_err(|_| Failure(500, "The secret couldn’t be sealed.".to_string()))?;
        Ok(hex(&[nonce.as_slice(), &sealed].concat()))
    }

    fn unseal(&self, sealed: &str) -> Api<String> {
        let bytes =
            unhex(sealed).ok_or_else(|| Failure(500, "A secret is damaged.".to_string()))?;
        if bytes.len() < 12 {
            return fail(500, "A secret is damaged.");
        }
        let (nonce, sealed) = bytes.split_at(12);
        let value = self
            .vault_cipher()?
            .decrypt(Nonce::from_slice(nonce), sealed)
            .map_err(|_| {
                Failure(
                    500,
                    "A secret can’t be opened: the server's VAULT_KEY may have changed."
                        .to_string(),
                )
            })?;
        String::from_utf8(value).map_err(|_| Failure(500, "A secret is damaged.".to_string()))
    }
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
    fn hex_comes_back() {
        assert_eq!(unhex(&hex(&[0, 15, 255])), Some(vec![0, 15, 255]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }
}
