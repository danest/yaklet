//! The emails yaklet sends, and the development inbox that catches them.
//!
//! Each email has an HTML version and a plain-text one. In production they
//! go out through Cloudflare Email Service (see `Directory::deliver`). On a
//! development server nothing is sent: every email is kept and shown at
//! `/dev/mail`, like Rails' letter_opener, and `/dev/mail/previews` shows each
//! kind with made-up details, like its mailer previews.

/// One email, ready to send.
#[derive(Debug, Clone, PartialEq)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: String,
}

/// The sign-in code someone asked for. `site` names where it works, such as
/// "chat.example.com", when the server knows.
pub fn sign_in_code(to: &str, code: &str, site: Option<&str>) -> Email {
    let subject = format!("Your yaklet sign-in code is {code}");
    let on = site.map(|site| format!(" on {site}")).unwrap_or_default();
    let text = format!(
        "Your yaklet sign-in code is {code}\n\n\
         It works for 10 minutes{on}. If you didn't ask for it, you can \
         ignore this email."
    );
    let body = format!(
        "<p style=\"margin:0 0 16px\">Here's your code to sign in to yaklet:</p>\
         <p style=\"margin:0 0 20px;padding:14px 0;border-radius:10px;background:#f3f7fd;\
            text-align:center;font:600 32px/1 'SF Mono',Menlo,Consolas,monospace;\
            letter-spacing:8px;color:#172b4d\">{code}</p>\
         <p style=\"margin:0;color:#51607a;font-size:14px\">It works for 10 \
            minutes{on}. If you didn't ask for it, you can ignore this email.</p>",
        code = escape(code),
        on = escape(&on),
    );
    Email {
        to: to.to_string(),
        subject,
        text,
        html: layout(&format!("Your code is {code}"), &body),
    }
}

/// An invitation to a workspace. `link` opens the web app's sign-in page,
/// and `site` names the server, when the server knows them.
pub fn invitation(
    to: &str,
    inviter: &str,
    workspace: &str,
    link: Option<&str>,
    site: Option<&str>,
) -> Email {
    let subject = format!("{inviter} invited you to {workspace} on yaklet");
    let how = match (link, site) {
        (Some(link), _) => format!("To join, sign in at {link} with this email address ({to})."),
        (None, Some(site)) => {
            format!("To join, sign in to {site} in yaklet with this email address ({to}).")
        }
        (None, None) => format!("To join, sign in to yaklet with this email address ({to})."),
    };
    let text = format!(
        "{inviter} invited you to join {workspace}, their team's chat on yaklet.\n\n{how}\n\n\
         If you weren't expecting this, you can ignore this email."
    );
    let button = match link {
        Some(link) => format!(
            "<p style=\"margin:0 0 20px\"><a href=\"{href}\" style=\"display:inline-block;\
                padding:11px 18px;border-radius:8px;background:#1f5fbf;color:#ffffff;\
                font-weight:600;text-decoration:none\">Join {workspace}</a></p>",
            href = escape(link),
            workspace = escape(workspace),
        ),
        None => String::new(),
    };
    let where_to = match (link, site) {
        (None, Some(site)) => format!(" to {}", escape(site)),
        _ => String::new(),
    };
    let body = format!(
        "<p style=\"margin:0 0 16px\"><strong>{inviter}</strong> invited you to join \
            <strong>{workspace}</strong>, their team's chat on yaklet.</p>\
         {button}\
         <p style=\"margin:0;color:#51607a;font-size:14px\">Sign in{where_to} with \
            {to} and the invitation will be waiting. If you weren't expecting this, you \
            can ignore this email.</p>",
        inviter = escape(inviter),
        workspace = escape(workspace),
        to = escape(to),
    );
    Email {
        to: to.to_string(),
        subject,
        text,
        html: layout(&format!("Join {workspace} on yaklet"), &body),
    }
}

/// A message someone missed, for [`missed`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Missed {
    /// Who said it.
    pub from: String,
    /// Where: "in a direct message", "in #sales", or "in a thread in #sales".
    pub place: String,
    /// What they said, or the start of it.
    pub text: String,
    /// Whether it was a mention of them, rather than a direct message.
    pub mention: bool,
}

/// Tells someone about direct messages and mentions they haven't read in
/// `workspace`: those in `missed`, and `more` besides.
pub fn missed(
    to: &str,
    workspace: &str,
    missed: &[Missed],
    more: usize,
    site: Option<&str>,
) -> Email {
    let total = missed.len() + more;
    let subject = match missed {
        [one] if more == 0 && one.mention => {
            format!("{} mentioned you in {workspace}", one.from)
        }
        [one] if more == 0 => format!("{} sent you a message in {workspace}", one.from),
        _ => format!("{total} messages for you in {workspace}"),
    };
    let on = site.map(|site| format!(" on {site}")).unwrap_or_default();
    let mut text = format!("While you were away from yaklet{on}:\n\n");
    for each in missed {
        text.push_str(&format!("{} {}:\n{}\n\n", each.from, each.place, each.text));
    }
    if more > 0 {
        text.push_str(&format!("…and {more} more.\n\n"));
    }
    text.push_str(
        "Open yaklet to reply. You get these when something for you is still unread \
         a while later and yaklet is closed; turn them off in your profile in yaklet.",
    );
    let items: String = missed
        .iter()
        .map(|each| {
            format!(
                "<div style=\"margin:0 0 14px;padding:12px 14px;border-radius:10px;\
                    background:#f3f7fd\">\
                 <div style=\"font-size:14px;color:#51607a;margin:0 0 4px\">\
                    <strong style=\"color:#172b4d\">{from}</strong> {place}</div>\
                 <div style=\"white-space:pre-wrap\">{text}</div></div>",
                from = escape(&each.from),
                place = escape(&each.place),
                text = escape(&each.text),
            )
        })
        .collect();
    let more_line = if more > 0 {
        format!("<p style=\"margin:0 0 16px;color:#51607a\">…and {more} more.</p>")
    } else {
        String::new()
    };
    let body = format!(
        "<p style=\"margin:0 0 16px\">While you were away from yaklet{on}:</p>\
         {items}{more_line}\
         <p style=\"margin:0;color:#51607a;font-size:14px\">Open yaklet to reply. You get \
            these when something for you is still unread a while later and yaklet is \
            closed; turn them off in your profile in yaklet.</p>",
        on = escape(&on),
    );
    Email {
        to: to.to_string(),
        subject,
        text,
        html: layout(&format!("{total} unread in {workspace}"), &body),
    }
}

/// The frame every email shares: the yaklet name, a white card, and a line
/// saying who sent it. Styles are inline, as most mail apps ignore the rest.
fn layout(preheader: &str, body: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"></head>\
         <body style=\"margin:0;padding:0;background:#eef2f7\">\
         <div style=\"display:none;max-height:0;overflow:hidden\">{preheader}</div>\
         <div style=\"padding:32px 16px;font:16px/1.5 -apple-system,BlinkMacSystemFont,\
            'Segoe UI',Roboto,Helvetica,Arial,sans-serif;color:#172b4d\">\
         <div style=\"max-width:480px;margin:0 auto\">\
         <p style=\"margin:0 0 16px;font-weight:700;font-size:20px;color:#1f5fbf\">yaklet</p>\
         <div style=\"background:#ffffff;border:1px solid #e6ebf2;border-radius:12px;\
            padding:28px\">{body}</div>\
         <p style=\"margin:16px 0 0;font-size:12px;color:#51607a\">Sent by yaklet, \
            open-source team chat.</p>\
         </div></div></body></html>",
        preheader = escape(preheader),
    )
}

/// Makes text safe to put in HTML, inside elements or quoted attributes.
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            c => escaped.push(c),
        }
    }
    escaped
}

// --- The development inbox ---

/// An email in the development inbox.
pub struct Caught {
    pub id: i64,
    pub email: Email,
    pub sent_at_ms: i64,
}

/// The kinds of email, with made-up details, for `/dev/mail/previews`.
pub fn previews() -> Vec<(&'static str, Email)> {
    vec![
        (
            "sign-in-code",
            sign_in_code("dana@example.com", "482913", Some("localhost")),
        ),
        (
            "invitation",
            invitation(
                "dana@example.com",
                "Ana",
                "Dev Team",
                Some("http://localhost:3000/signin?email=dana%40example.com"),
                Some("localhost"),
            ),
        ),
        (
            "invitation-without-link",
            invitation(
                "dana@example.com",
                "Ana",
                "Dev Team",
                None,
                Some("localhost"),
            ),
        ),
        (
            "missed-messages",
            missed(
                "dana@example.com",
                "Dev Team",
                &[
                    Missed {
                        from: "Bob".to_string(),
                        place: "in a direct message".to_string(),
                        text: "Can you cover the front desk on Saturday?".to_string(),
                        mention: false,
                    },
                    Missed {
                        from: "Ana".to_string(),
                        place: "in #sales".to_string(),
                        text: "@Dana the new price list is up.".to_string(),
                        mention: true,
                    },
                ],
                1,
                Some("localhost"),
            ),
        ),
        (
            "missed-mention",
            missed(
                "dana@example.com",
                "Dev Team",
                &[Missed {
                    from: "Ana".to_string(),
                    place: "in a thread in #sales".to_string(),
                    text: "@Dana can you check these numbers?".to_string(),
                    mention: true,
                }],
                0,
                Some("localhost"),
            ),
        ),
    ]
}

/// What the inbox page lists down its side.
pub struct Item {
    pub title: String,
    pub detail: String,
    pub href: String,
    pub chosen: bool,
}

/// The inbox page: emails down the left, the chosen one on the right, as
/// it would look in a mail app or as plain text.
pub fn inbox_page(
    heading: &str,
    switch: (&str, &str),
    items: &[Item],
    shown: Option<&Email>,
    as_text: bool,
    base: &str,
    latest: Option<i64>,
) -> String {
    let list: String = if items.is_empty() {
        "<p class=\"empty\">Nothing yet. Sign in with an email address or invite someone, \
         and what yaklet sends shows up here.</p>"
            .to_string()
    } else {
        items
            .iter()
            .map(|item| {
                format!(
                    "<a class=\"item{chosen}\" href=\"{href}\"><b>{title}</b><span>{detail}</span></a>",
                    chosen = if item.chosen { " chosen" } else { "" },
                    href = escape(&item.href),
                    title = escape(&item.title),
                    detail = escape(&item.detail),
                )
            })
            .collect()
    };
    let viewer = match shown {
        Some(email) => {
            let (html_tab, text_tab) = if as_text {
                ("", " chosen")
            } else {
                (" chosen", "")
            };
            let content = if as_text {
                format!("<pre>{}</pre>", escape(&email.text))
            } else {
                // Links in the email open in a new tab, out of the sandbox:
                // the invitation's Join button can't work inside the frame.
                let html = email
                    .html
                    .replacen("<head>", "<head><base target=\"_blank\">", 1);
                format!(
                    "<iframe sandbox=\"allow-popups allow-popups-to-escape-sandbox\" \
                     title=\"The email\" srcdoc=\"{}\"></iframe>",
                    escape(&html)
                )
            };
            format!(
                "<header><h2>{subject}</h2><p>To {to}</p>\
                 <nav><a class=\"tab{html_tab}\" href=\"{base}\">HTML</a>\
                 <a class=\"tab{text_tab}\" href=\"{base}{join}view=text\">Text</a></nav></header>\
                 {content}",
                subject = escape(&email.subject),
                to = escape(&email.to),
                base = escape(base),
                join = if base.contains('?') { "&amp;" } else { "?" },
            )
        }
        None => String::new(),
    };
    // Reloads when a new email arrives, so the page can stay open. The
    // server holds each check until there's news or 25 seconds pass.
    let refresh = match latest {
        Some(latest) => format!(
            "<script>(async () => {{\
               for (;;) {{\
                 try {{\
                   const r = await fetch('/dev/mail/latest?after={latest}');\
                   const {{ id }} = await r.json();\
                   if (id !== {latest}) {{ location.href = '/dev/mail'; return; }}\
                 }} catch {{ await new Promise((done) => setTimeout(done, 5000)); }}\
               }}\
             }})();</script>"
        ),
        None => String::new(),
    };
    let clear = if latest.is_some() && !items.is_empty() {
        "<form method=\"post\" action=\"/dev/mail/clear\"><button>Empty the inbox</button></form>"
    } else {
        ""
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{heading} · yaklet</title>\
         <style>{INBOX_CSS}</style></head><body>\
         <div class=\"bar\"><b>yaklet</b> {heading}<span class=\"spacer\"></span>\
           <a href=\"{switch_href}\">{switch_label}</a></div>\
         <main><aside>{list}{clear}</aside><section>{viewer}</section></main>\
         {refresh}</body></html>",
        heading = escape(heading),
        switch_href = escape(switch.0),
        switch_label = escape(switch.1),
    )
}

const INBOX_CSS: &str = "
* { box-sizing: border-box; }
body { margin: 0; font: 14px/1.43 -apple-system, BlinkMacSystemFont, sans-serif;
  color: #172b4d; background: #ffffff; }
.bar { height: 44px; display: flex; align-items: center; gap: 8px; padding: 0 16px;
  background: #c2560c; color: #ffffff; }
.bar a { color: #fde3cf; text-decoration: none; }
.bar a:hover { color: #ffffff; }
.spacer { flex: 1; }
main { display: flex; height: calc(100vh - 44px); }
aside { width: 300px; flex: none; overflow-y: auto; background: #eef2f7;
  border-right: 1px solid #e6ebf2; padding: 8px; }
.item { display: block; padding: 8px 10px; border-radius: 8px; color: inherit;
  text-decoration: none; margin-bottom: 2px; }
.item b, .item span { display: block; overflow: hidden; text-overflow: ellipsis;
  white-space: nowrap; }
.item span { font-size: 12px; color: #51607a; }
.item:hover { background: #e2e8f1; }
.item.chosen { background: #e4eefc; color: #174a96; }
.empty { color: #51607a; padding: 8px; }
form { padding: 8px; }
button { font: inherit; color: #51607a; background: none; border: 0; cursor: pointer;
  padding: 0; }
button:hover { color: #172b4d; }
section { flex: 1; display: flex; flex-direction: column; min-width: 0; }
header { padding: 16px 20px 0; border-bottom: 1px solid #e6ebf2; }
header h2 { margin: 0; font-size: 17px; }
header p { margin: 2px 0 10px; color: #51607a; font-size: 13px; }
nav { display: flex; gap: 16px; }
.tab { padding: 6px 0; color: #51607a; text-decoration: none;
  border-bottom: 2px solid transparent; }
.tab.chosen { color: #1f5fbf; border-color: #1f5fbf; }
iframe { flex: 1; width: 100%; border: 0; }
pre { flex: 1; margin: 0; padding: 20px; white-space: pre-wrap; font: 13px/1.5 Menlo,
  monospace; overflow: auto; }
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_people_type_cannot_change_the_email() {
        let email = invitation(
            "dana@example.com",
            "Ana <script>",
            "Tom & Jerry's \"Café\"",
            Some("https://yaklet.app/signin?email=dana%40example.com"),
            Some("localhost"),
        );
        assert!(email.html.contains("Ana &lt;script&gt;"));
        assert!(
            email
                .html
                .contains("Tom &amp; Jerry&#39;s &quot;Café&quot;")
        );
        assert!(!email.html.contains("<script>"));
        // The plain-text version reads naturally.
        assert!(
            email
                .text
                .starts_with("Ana <script> invited you to join Tom & Jerry's")
        );
        assert!(
            email
                .text
                .contains("sign in at https://yaklet.app/signin?email=dana%40example.com")
        );
        assert_eq!(
            email.subject,
            "Ana <script> invited you to Tom & Jerry's \"Café\" on yaklet"
        );
    }

    #[test]
    fn an_unknown_server_isnt_named() {
        let code = sign_in_code("dana@example.com", "482913", None);
        assert!(code.text.contains("It works for 10 minutes. If"));
        let invite = invitation("dana@example.com", "Ana", "Dev Team", None, None);
        assert!(
            invite
                .text
                .contains("sign in to yaklet with this email address")
        );
        assert!(!invite.text.contains(" api"));
    }

    #[test]
    fn a_sign_in_code_is_in_the_subject_and_both_versions() {
        let email = sign_in_code("dana@example.com", "482913", Some("yaklet.example.com"));
        assert_eq!(email.subject, "Your yaklet sign-in code is 482913");
        assert!(email.text.contains("482913"));
        assert!(email.html.contains(">482913</p>"));
        assert!(email.text.contains("yaklet.example.com"));
    }

    #[test]
    fn the_inbox_shows_the_email_without_running_it() {
        let email = invitation(
            "dana@example.com",
            "Ana",
            "Dev Team",
            None,
            Some("localhost"),
        );
        let page = inbox_page(
            "Inbox",
            ("/dev/mail/previews", "Previews"),
            &[],
            Some(&email),
            false,
            "/dev/mail?id=1",
            Some(1),
        );
        // The email sits in a sandboxed frame, escaped into its attribute.
        assert!(page.contains("<iframe sandbox=\"allow-popups allow-popups-to-escape-sandbox\""));
        assert!(page.contains("&lt;base target=&quot;_blank&quot;&gt;"));
        assert!(page.contains("srcdoc=\"&lt;!doctype html&gt;"));
        assert!(page.contains("href=\"/dev/mail?id=1&amp;view=text\""));
    }
}
