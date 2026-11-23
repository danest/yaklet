//! What's left to spend at each service the workspace uses with its own
//! key, as the service says, for the Integrations page: TinyFish's wallet
//! (web.rs), and the model gateway's credits or the key's limit (models.rs).
//!
//! Owners and admins only. Asked afresh each time, all at once, each
//! service for at most [`BALANCE_WAIT`]. With what the server provides
//! ("use yaklet's"), there's nothing of the workspace's to show: what it
//! may use is said on the page instead.

use std::future::Future;
use std::time::Duration;

use futures_util::future::{Either, select};
use yaklet_protocol::api::Balance;

use super::*;

/// The longest a service is waited for.
const BALANCE_WAIT: Duration = Duration::from_secs(8);

impl Workspace {
    /// What's left at each service with a key of the workspace's own.
    pub(super) async fn balances(&self, caller: &Identity) -> Api<Vec<Balance>> {
        if !caller.role.unwrap_or_default().manages_people() || caller.guest {
            return fail(403, "Only owners and admins see what’s left to spend.");
        }
        // With agents off, nothing's asked of the services they'd use.
        if !self.ai().agents {
            return Ok(Vec::new());
        }
        let (tinyfish, models) =
            futures_util::join!(self.tinyfish_balance(), self.gateway_balance());
        // One that can't be asked doesn't keep the other from showing.
        let said = |asked: Api<Option<Balance>>, integration: &str, name: &str| match asked {
            Ok(balance) => balance,
            Err(_) => Some(Balance {
                integration: integration.to_string(),
                said: format!("{name} couldn’t be asked what’s left just now."),
                low: false,
            }),
        };
        Ok([
            said(tinyfish, "tinyfish", "TinyFish"),
            said(models, "models", "The gateway"),
        ]
        .into_iter()
        .flatten()
        .collect())
    }
}

/// What `asked` answers, or `None` if it takes longer than
/// [`BALANCE_WAIT`].
pub(super) async fn within<T>(asked: impl Future<Output = T>) -> Option<T> {
    let asked = Box::pin(asked);
    let late = Box::pin(Delay::from(BALANCE_WAIT));
    match select(asked, late).await {
        Either::Left((answer, _)) => Some(answer),
        Either::Right(_) => None,
    }
}

/// An amount of US dollars as people write it: $21.44, or -$1.20.
pub(super) fn dollars(amount: f64) -> String {
    if amount < 0.0 {
        format!("-${:.2}", -amount)
    } else {
        format!("${amount:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dollars_are_written_as_people_write_them() {
        assert_eq!(dollars(21.44), "$21.44");
        assert_eq!(dollars(0.0), "$0.00");
        assert_eq!(dollars(-1.2), "-$1.20");
        assert_eq!(dollars(100.5), "$100.50");
    }
}
