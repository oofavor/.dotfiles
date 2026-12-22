use crate::state::ItemAction;
use std::borrow::Cow;

fn command(action: &ItemAction) -> Option<Cow<'_, str>> {
    match action {
        ItemAction::LaunchApp(app) => Some(app.command.join(" ")),
        ItemAction::SshConnect { host, .. } => Some(format!("ssh {host}")),
        ItemAction::OpenProject(tm) => return Some(Cow::Borrowed(&tm.path)),
        ItemAction::RexSession(rx) => Some(match &rx.endpoint {
            Some(ep) => format!(
                "rex-rune {}",
                crate::sources::rex_deep_link(ep, &rx.session_id)
            ),
            None => format!("rex-rune --session {}", rx.session_id),
        }),
        ItemAction::RexCreate {
            name, host_label, ..
        } => {
            let mut parts = vec!["rex".to_string()];
            if host_label != "local" {
                parts.push("-S".into());
                parts.push(host_label.clone());
            }
            parts.extend(["session".into(), "new".into()]);
            if !name.is_empty() {
                parts.push(name.clone());
            }
            Some(parts.join(" "))
        }
        ItemAction::RunShell(cmd) => return Some(Cow::Borrowed(cmd)),
        _ => None,
    }
    .map(Cow::Owned)
}

mod view;
pub use view::*;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_previews_use_display_values_only() {
        let project = crate::sources::TmuxEntry {
            name: "Demo".into(),
            session_name: "demo".into(),
            path: "/demo".into(),
            detail: String::new(),
            is_session: false,
            window_id: None,
        };
        assert_eq!(
            command(&ItemAction::OpenProject(project)).as_deref(),
            Some("/demo")
        );
        let app = crate::apps::DesktopApp {
            command: vec!["demo".into(), "--new".into()],
            ..Default::default()
        };
        assert_eq!(
            command(&ItemAction::LaunchApp(app)).as_deref(),
            Some("demo --new")
        );
        let mut session = crate::sources::RexEntry {
            session_id: "a b".into(),
            label: String::new(),
            host_label: String::new(),
            endpoint: None,
            is_local: true,
        };
        assert_eq!(
            command(&ItemAction::RexSession(session.clone())).as_deref(),
            Some("rex-rune --session a b")
        );
        session.endpoint = Some("host:42".into());
        assert_eq!(
            command(&ItemAction::RexSession(session)).as_deref(),
            Some("rex-rune rex://session?host=host%3A42&session=a%20b")
        );
        let ssh = ItemAction::SshConnect {
            host: "demo".into(),
            copy_value: "not the label".into(),
        };
        assert_eq!(command(&ssh).as_deref(), Some("ssh demo"));
        let create = |name: &str, host: &str| ItemAction::RexCreate {
            name: name.into(),
            host_label: host.into(),
            endpoint: None,
        };
        assert_eq!(
            command(&create("", "local")).as_deref(),
            Some("rex session new")
        );
        assert_eq!(
            command(&create("test", "box")).as_deref(),
            Some("rex -S box session new test")
        );
        assert_eq!(
            command(&ItemAction::RunShell("echo ok".into())).as_deref(),
            Some("echo ok")
        );
        assert_eq!(command(&ItemAction::CopyValue("private".into())), None);
    }
}
