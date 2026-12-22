//! Page probe: ask a live page whether it is playing audio, showing
//! picture in picture, allowed to notify, or holds unsaved form input, so the governor never freezes or sleeps it.
//!
//! Sent as `Runtime.evaluate` over the engine's in-process DevTools channel.
//! Frozen pages cannot run it, so the governor probes hidden tabs before the
//! freeze deadline (probe every tick, freeze after 2 min).

use serde_json::{Value, json};

use crate::Protection;

/// The JavaScript run in the page. Self-contained, no side effects.
pub const EXPRESSION: &str = r#"(async () => {
  const media = [...document.querySelectorAll('audio, video')];
  const audio = media.some(m => !m.paused && !m.ended && !m.muted && m.volume > 0 && m.readyState > 2);
  // Sites allowed to use the microphone (meetings): a silent call plays
  // no sound, so its tab must not be taken for an idle one.
  let mic = false;
  try { mic = (await navigator.permissions.query({ name: 'microphone' })).state === 'granted'; } catch {}
  // Picture in picture, and sites allowed to notify (mail, chat): pausing
  // them would stop the video or the notifications.
  const live = mic || !!document.pictureInPictureElement
    || (typeof Notification !== 'undefined' && Notification.permission === 'granted');
  const fields = [...document.querySelectorAll('input, textarea')];
  const edited = fields.some(f => {
    if (f.type === 'checkbox' || f.type === 'radio') return f.checked !== f.defaultChecked;
    if (['hidden', 'submit', 'button', 'reset', 'image', 'file', 'password'].includes(f.type)) return false;
    return f.value !== f.defaultValue;
  });
  const editable = document.activeElement && document.activeElement.isContentEditable;
  // Now playing (media card): the page's Media Session metadata.
  const md = navigator.mediaSession && navigator.mediaSession.metadata;
  const art = md && md.artwork && md.artwork.length ? String(md.artwork[md.artwork.length - 1].src || '') : '';
  const meta = md ? { title: String(md.title || '').slice(0, 200), artist: String(md.artist || '').slice(0, 200),
    art: /^https:/.test(art) ? art.slice(0, 2000) : '' } : null;
  return { audio, form: edited || !!editable, live, meta };
})()"#;

/// `Runtime.evaluate` parameters for the probe.
pub fn params() -> Value {
    json!({ "expression": EXPRESSION, "returnByValue": true, "awaitPromise": true, "silent": true })
}

/// Fold a probe reply into a tab's protection. Unparseable replies change
/// nothing (fail safe: keep the previous flags).
pub fn apply(reply: &Value, mut current: Protection) -> Protection {
    let Some(v) = reply.get("result").and_then(|r| r.get("value")) else {
        return current;
    };
    if let Some(a) = v.get("audio").and_then(Value::as_bool) {
        current.playing_audio = a;
    }
    if let Some(f) = v.get("form").and_then(Value::as_bool) {
        current.unsaved_form = f;
    }
    if let Some(l) = v.get("live").and_then(Value::as_bool) {
        current.live = l;
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_reply_keeping_other_flags() {
        let base = Protection {
            agent_active: true,
            ..Default::default()
        };
        let reply = json!({"result": {"type": "object", "value": {"audio": true, "form": false}}});
        let p = apply(&reply, base);
        assert!(p.playing_audio && !p.unsaved_form && p.agent_active);
        let p = apply(
            &json!({"result": {"value": {"audio": false, "form": true}}}),
            p,
        );
        assert!(!p.playing_audio && p.unsaved_form);
    }

    #[test]
    fn garbage_is_ignored() {
        let base = Protection {
            unsaved_form: true,
            ..Default::default()
        };
        assert_eq!(apply(&json!({"exceptionDetails": {}}), base), base);
        assert_eq!(apply(&Value::Null, base), base);
    }

    #[test]
    fn params_shape() {
        assert_eq!(params()["returnByValue"], true);
        assert!(
            params()["expression"]
                .as_str()
                .unwrap()
                .contains("defaultValue")
        );
    }
}
