// i18n:allow-begin MouseInc importer diagnostics and Chinese fallback names
//! MouseInc.json -> Mousetroke native [`Config`] importer (clean-room).
//!
//! Converts `MouseInc.json` into a native [`Config`] alongside an import report
//! listing any features without a direct Mousetroke equivalent.

use std::collections::HashMap;
use std::fmt::Write as _;

use serde::Deserialize;

use crate::edge;
use crate::schema::{
    Action, AppMatch, Binding, Config, Gesture, MouseButton, PatternKey, Scope, ScopeKind,
    Settings, Step, WindowOpKind,
};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawConfig {
    excludes: Vec<String>,
    gestures: Vec<RawGesture>,
    match_global: Vec<RawBinding>,
    match_custom: Vec<RawCustomGroup>,
    wheel_edge: RawWheelEdge,
    hot_corner: RawHotCorner,
    hotkeys: Vec<RawHotkey>,
    ignore_full_screen: Option<bool>,
    mouse_gesture: RawMouseGesture,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawGesture {
    sign: String,
    data: Vec<i32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawBinding {
    name: String,
    sign: String,
    valid: Option<bool>,
    actions: Vec<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawCustomGroup {
    name: String,
    #[serde(rename = "Match")]
    matches: Vec<String>,
    ignore_global: bool,
    list: Vec<RawBinding>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawWheelEdge {
    open: bool,
    top: Option<RawEdgeEntry>,
    bottom: Option<RawEdgeEntry>,
    left: Option<RawEdgeEntry>,
    right: Option<RawEdgeEntry>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawEdgeEntry {
    name: String,
    valid: Option<bool>,
    up_actions: Vec<Vec<String>>,
    down_actions: Vec<Vec<String>>,
    press_actions: Vec<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawHotCorner {
    open: bool,
    top_left: Option<RawCornerEntry>,
    top_right: Option<RawCornerEntry>,
    bottom_left: Option<RawCornerEntry>,
    bottom_right: Option<RawCornerEntry>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawCornerEntry {
    name: String,
    valid: Option<bool>,
    actions: Vec<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawHotkey {
    name: String,
    keys: String,
    valid: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawMouseGesture {
    draw_color: Option<String>,
    draw_result: Option<bool>,
    draw_trace: Option<bool>,
    font_size: Option<u32>,
    start_distance: Option<u32>,
    timeout: Option<u32>,
    trace_width: Option<f64>,
}

#[derive(Debug, Default, Clone)]
pub struct ImportStats {
    pub gestures: usize,
    pub scopes: usize,
    pub excludes: usize,
    pub enabled: usize,
    pub disabled: usize,
    pub skipped: usize,
    pub edges: usize,
    pub corners: usize,
}

#[derive(Debug, Clone)]
pub struct ImportResult {
    pub config: Config,
    pub notes: Vec<String>,
    pub stats: ImportStats,
}

/// Parse a `MouseInc.json` string and convert it into a native [`Config`].
pub fn import_json(input: &str) -> Result<ImportResult, serde_json::Error> {
    let trimmed = input.strip_prefix('\u{feff}').unwrap_or(input);
    let raw: RawConfig = serde_json::from_str(trimmed)?;
    Ok(convert(raw))
}

fn stable_id(prefix: &str, parts: &[&str]) -> String {
    // Simple deterministic FNV-1a 40-bit hex id to avoid extra deps.
    let mut hash: u64 = 0xcbf29ce484222325;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            hash ^= b'|' as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        for b in part.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    let mut out = String::with_capacity(prefix.len() + 11);
    let _ = write!(&mut out, "{prefix}-{:010x}", hash & 0x0000_00ff_ffff_ffff);
    out
}

fn normalize_trace_points(points: &[i32]) -> Vec<i32> {
    // Mousetroke's recognizer divides each delta by 50 (integer division).
    // MouseInc stores 0..100 coordinates where segments like 20, 30, 40 get truncated to 0.
    // Convert each segment to an 8-way unit direction (step = 50), matching `recognizer::record_points`.
    let tan = std::f64::consts::FRAC_PI_8.tan();
    let dir8 = |dx: i32, dy: i32| -> (i32, i32) {
        let (ax, ay) = (dx.abs() as f64, dy.abs() as f64);
        if ay < ax * tan {
            (dx.signum(), 0)
        } else if ax < ay * tan {
            (0, dy.signum())
        } else {
            (dx.signum(), dy.signum())
        }
    };

    let mut dirs: Vec<(i32, i32)> = Vec::new();
    for w in points.chunks_exact(2).collect::<Vec<_>>().windows(2) {
        let dx = w[1][0] - w[0][0];
        let dy = w[1][1] - w[0][1];
        if dx == 0 && dy == 0 {
            continue;
        }
        let d = dir8(dx, dy);
        if d == (0, 0) {
            continue;
        }
        if dirs.last().copied() != Some(d) {
            dirs.push(d);
        }
    }
    if dirs.is_empty() {
        return points.to_vec();
    }

    let mut out = vec![0i32, 0i32];
    let (mut x, mut y) = (0i32, 0i32);
    let (mut min_x, mut min_y) = (0i32, 0i32);
    for (dx, dy) in dirs {
        x += dx * 50;
        y += dy * 50;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        out.push(x);
        out.push(y);
    }
    for pair in out.chunks_exact_mut(2) {
        pair[0] -= min_x;
        pair[1] -= min_y;
    }
    out
}

fn trace_pattern(points: &[i32]) -> Vec<Step> {
    // Complex gestures with >= 5 vertices (P, R, B, C, O, M, W, S, Z, N, h, SQUARE, 3, g)
    // match far more naturally as 64-point normalized Shape templates (like MouseInc's curve matching).
    let step = if points.len() >= 10 {
        let raw: Vec<(f64, f64)> = points.chunks_exact(2).map(|p| (p[0] as f64, p[1] as f64)).collect();
        if let Some(norm) = crate::shape::normalize(&raw) {
            Step::Shape {
                templates: vec![crate::shape::encode(&norm)],
            }
        } else {
            Step::Trace {
                points: normalize_trace_points(points),
            }
        }
    } else {
        Step::Trace {
            points: normalize_trace_points(points),
        }
    };
    vec![
        Step::Press {
            key: PatternKey::Mouse(MouseButton::Right),
        },
        step,
    ]
}

fn convert_sendkeys(spec: &str) -> (Option<String>, Option<&'static str>) {
    let tokens: Vec<&str> = spec.split('+').map(str::trim).filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return (None, None);
    }

    if tokens.len() == 1 {
        let sys = match tokens[0].to_ascii_lowercase().as_str() {
            "volumeup" => Some("VOLUME_UP"),
            "volumedown" => Some("VOLUME_DOWN"),
            "volumemute" => Some("VOLUME_MUTE"),
            "medianext" => Some("MEDIA_NEXT"),
            "mediaprev" => Some("MEDIA_PREV"),
            "mediaplaypause" => Some("MEDIA_PLAY_PAUSE"),
            "mediastop" => Some("MEDIA_STOP"),
            _ => None,
        };
        if let Some(k) = sys {
            return (None, Some(k));
        }
    }

    let mut mods: Vec<&'static str> = Vec::new();
    let mut keys: Vec<String> = Vec::new();

    for tok in tokens {
        let low = tok.to_ascii_lowercase();
        let mod_prefix = match low.as_str() {
            "ctrl" | "control" => Some("^"),
            "alt" => Some("%"),
            "shift" => Some("+"),
            "win" | "lwin" | "rwin" => Some("#"),
            _ => None,
        };
        if let Some(p) = mod_prefix {
            if !mods.contains(&p) {
                mods.push(p);
            }
            continue;
        }
        let mapped = match low.as_str() {
            "enter" | "return" => Some("{ENTER}".to_string()),
            "esc" | "escape" => Some("{ESC}".to_string()),
            "tab" => Some("{TAB}".to_string()),
            "space" => Some("{SPACE}".to_string()),
            "backspace" | "bs" => Some("{BACKSPACE}".to_string()),
            "delete" | "del" => Some("{DELETE}".to_string()),
            "insert" | "ins" => Some("{INSERT}".to_string()),
            "home" => Some("{HOME}".to_string()),
            "end" => Some("{END}".to_string()),
            "pgup" | "pageup" => Some("{PGUP}".to_string()),
            "pgdn" | "pagedown" => Some("{PGDN}".to_string()),
            "up" => Some("{UP}".to_string()),
            "down" => Some("{DOWN}".to_string()),
            "left" => Some("{LEFT}".to_string()),
            "right" => Some("{RIGHT}".to_string()),
            "prtsc" | "printscreen" => Some("{PRTSC}".to_string()),
            "volumemute" => Some("{VOLUME_MUTE}".to_string()),
            "volumeup" => Some("{VOLUME_UP}".to_string()),
            "volumedown" => Some("{VOLUME_DOWN}".to_string()),
            _ if is_fkey(&low) => Some(format!("{{{}}}", low.to_ascii_uppercase())),
            _ if tok.len() == 1 => Some(low),
            _ => Some(format!("{{{}}}", tok.to_ascii_uppercase())),
        };
        if let Some(k) = mapped {
            keys.push(k);
        }
    }

    if keys.is_empty() && !mods.is_empty() {
        let single = match mods[0] {
            "#" => "{LWIN}",
            "^" => "{LCTRL}",
            "%" => "{LALT}",
            "+" => "{LSHIFT}",
            _ => "{LWIN}",
        };
        return (Some(single.to_string()), None);
    }

    let body = keys.concat();
    let seq = if keys.len() > 1 && !mods.is_empty() {
        format!("{}({body})", mods.concat())
    } else {
        format!("{}{body}", mods.concat())
    };
    (Some(seq), None)
}

fn is_fkey(low: &str) -> bool {
    if let Some(rest) = low.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u8>() {
            return (1..=24).contains(&n);
        }
    }
    false
}

fn replace_url_vars(s: &str) -> String {
    s.replace("%tempstr%", "%MS_SELECTED_TEXT%")
        .replace("%clipboard%", "%MS_CLIPBOARD_TEXT%")
        .replace("%filepath%", "%MS_EXE%")
}

fn replace_shell_vars(s: &str) -> String {
    s.replace("%tempstr%", "%MS_SELECTED_TEXT%")
        .replace("%clipboard%", "%MS_CLIPBOARD_TEXT%")
        .replace("%filepath%", "%MS_EXE%")
}

fn parse_cmd_console(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    let lower = trimmed.to_ascii_lowercase();
    for prefix in ["cmd.exe /k ", "cmd /k "] {
        if lower.starts_with(prefix) {
            return Some(format!("/k {}", trimmed[prefix.len()..].trim()));
        }
    }
    None
}

fn convert_actions(actions: &[Vec<String>], label: &str, notes: &mut Vec<String>) -> Action {
    if actions.is_empty() {
        return Action::Shell {
            script: "rem empty action".into(),
        };
    }

    // MouseInc idiom: [["Internal", "tempstr"], ["Execute", "...%tempstr%..."]]
    if actions.len() == 2
        && actions[0].len() >= 2
        && actions[0][0] == "Internal"
        && actions[0][1] == "tempstr"
        && actions[1].first().map(String::as_str) == Some("Execute")
    {
        let cmd = actions[1].get(1).map(String::as_str).unwrap_or("");
        if cmd.starts_with("http://") || cmd.starts_with("https://") {
            return Action::OpenUrl {
                url_template: replace_url_vars(cmd),
                browser: None,
                search: true,
            };
        }
        if let Some(args) = parse_cmd_console(cmd) {
            return Action::LaunchApp {
                exe: "cmd.exe".into(),
                args: Some(replace_shell_vars(&args)),
                elevate: false,
                win_class: None,
                win_title: None,
                regex: false,
                if_running: crate::schema::IfRunning::RunAgain,
                activate_by_identity: false,
            };
        }
        return Action::Shell {
            script: replace_shell_vars(cmd),
        };
    }

    let first = &actions[0];
    let kind = first.first().map(String::as_str).unwrap_or("");
    let arg1 = first.get(1).map(String::as_str).unwrap_or("");

    if actions.len() > 1 {
        notes.push(format!(
            "`{label}` 含多步动作 {} 步，已转换首步 `{kind}`",
            actions.len()
        ));
    }

    match kind {
        "SendKeys" => {
            let (ks, sys) = convert_sendkeys(arg1);
            if let Some(sys_key) = sys {
                return Action::SystemKey {
                    key: sys_key.into(),
                    step: None,
                };
            }
            if let Some(keys) = ks {
                return Action::KeySequence {
                    keys,
                    mode: Default::default(),
                    secured: false,
                };
            }
            notes.push(format!("`{label}` 无法解析按键 `{arg1}`"));
            Action::KeySequence {
                keys: arg1.into(),
                mode: Default::default(),
                secured: false,
            }
        }
        "Window" => match arg1.to_ascii_lowercase().as_str() {
            "close" => Action::WindowOp {
                op: WindowOpKind::Close,
                allow_child: false,
            },
            "closesimilar" => {
                notes.push(format!(
                    "`{label}` 原为 `Window.CloseSimilar`，Mousetroke 暂无该原生操作，已暂映射为 `window_op: close`"
                ));
                Action::WindowOp {
                    op: WindowOpKind::Close,
                    allow_child: false,
                }
            }
            "maximize" => Action::WindowOp {
                op: WindowOpKind::ToggleMaximize,
                allow_child: false,
            },
            "minimize" => Action::WindowOp {
                op: WindowOpKind::Minimize,
                allow_child: false,
            },
            "topmost" => Action::WindowOp {
                op: WindowOpKind::ToggleTopmost,
                allow_child: false,
            },
            "hidetray" => Action::WindowOp {
                op: WindowOpKind::HideToTray,
                allow_child: false,
            },
            _ => {
                notes.push(format!("`{label}` 未知窗口操作 `Window.{arg1}`，已转为占位"));
                Action::Shell {
                    script: format!("rem MouseInc Window.{arg1}"),
                }
            }
        },
        "Execute" => {
            if arg1.starts_with("http://") || arg1.starts_with("https://") {
                return Action::OpenUrl {
                    url_template: replace_url_vars(arg1),
                    browser: None,
                    search: false,
                };
            }
            if let Some(args) = parse_cmd_console(arg1) {
                return Action::LaunchApp {
                    exe: "cmd.exe".into(),
                    args: Some(replace_shell_vars(&args)),
                    elevate: false,
                    win_class: None,
                    win_title: None,
                    regex: false,
                    if_running: crate::schema::IfRunning::RunAgain,
                    activate_by_identity: false,
                };
            }
            let stripped = arg1.trim();
            if stripped.starts_with('"')
                && stripped.ends_with('"')
                && stripped.matches('"').count() == 2
            {
                return Action::LaunchApp {
                    exe: stripped[1..stripped.len() - 1].into(),
                    args: None,
                    elevate: false,
                    win_class: None,
                    win_title: None,
                    regex: false,
                    if_running: Default::default(),
                    activate_by_identity: false,
                };
            }
            let is_simple_exe = !stripped.is_empty()
                && stripped
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-\\:".contains(&b))
                && !stripped.to_ascii_lowercase().ends_with(".vbs");
            if is_simple_exe {
                let exe = if stripped.to_ascii_lowercase().ends_with(".exe") {
                    stripped.to_string()
                } else {
                    format!("{stripped}.exe")
                };
                return Action::LaunchApp {
                    exe,
                    args: None,
                    elevate: false,
                    win_class: None,
                    win_title: None,
                    regex: false,
                    if_running: Default::default(),
                    activate_by_identity: false,
                };
            }
            Action::Shell {
                script: replace_shell_vars(arg1),
            }
        }
        "Screenshot" => {
            let id = match arg1.to_ascii_lowercase().as_str() {
                "stick" => "capture.pin",
                "ocr" => "capture.ocr",
                _ => "capture.snip",
            };
            Action::Preset {
                id: id.into(),
                params: Default::default(),
            }
        }
        "Internal" => {
            if arg1.eq_ignore_ascii_case("settings") {
                return Action::Preset {
                    id: "mousetroke.settings".into(),
                    params: Default::default(),
                };
            }
            notes.push(format!("`{label}` 原为内部动作 `Internal.{arg1}`，已转为占位"));
            Action::Shell {
                script: format!("rem MouseInc Internal.{arg1}"),
            }
        }
        "SetBrightness" => match arg1.to_ascii_lowercase().as_str() {
            "up" => Action::SystemKey {
                key: "BRIGHTNESS_UP".into(),
                step: None,
            },
            "down" => Action::SystemKey {
                key: "BRIGHTNESS_DOWN".into(),
                step: None,
            },
            _ => {
                notes.push(format!("`{label}` 原为 `SetBrightness.{arg1}`，已转为占位"));
                Action::Shell {
                    script: format!("rem MouseInc SetBrightness.{arg1}"),
                }
            }
        },
        _ => {
            notes.push(format!(
                "`{label}` 动作类型 `{kind}` (`{arg1}`) 暂未原生映射，已转为占位"
            ));
            Action::Shell {
                script: format!("rem MouseInc {kind}: {arg1}"),
            }
        }
    }
}

fn convert_binding(
    item: &RawBinding,
    scope_key: &str,
    gesture_points: &HashMap<String, Vec<i32>>,
    gesture_lib_ids: &HashMap<String, String>,
    notes: &mut Vec<String>,
    stats: &mut ImportStats,
) -> Option<Binding> {
    let sign = item.sign.as_str();
    let name = if item.name.is_empty() {
        sign
    } else {
        item.name.as_str()
    };
    let valid = item.valid.unwrap_or(true);

    let (pattern, gesture_ref) = match sign {
        "WheelSwitchUp" => (
            vec![
                Step::Press {
                    key: PatternKey::Mouse(MouseButton::Right),
                },
                Step::Press {
                    key: PatternKey::Wheel(-1),
                },
            ],
            None,
        ),
        "WheelSwitchDown" => (
            vec![
                Step::Press {
                    key: PatternKey::Mouse(MouseButton::Right),
                },
                Step::Press {
                    key: PatternKey::Wheel(1),
                },
            ],
            None,
        ),
        _ => {
            if let Some(pts) = gesture_points.get(sign) {
                (trace_pattern(pts), gesture_lib_ids.get(sign).cloned())
            } else {
                notes.push(format!(
                    "[{scope_key}] 手势 `{name}` 的 Sign=`{sign}` 未在 Gestures 表中找到，已跳过"
                ));
                stats.skipped += 1;
                return None;
            }
        }
    };

    let action = convert_actions(&item.actions, &format!("{scope_key}/{name}"), notes);
    if valid {
        stats.enabled += 1;
    } else {
        stats.disabled += 1;
    }

    Some(Binding {
        id: stable_id("mi", &[scope_key, sign, name, if valid { "true" } else { "false" }]),
        name: name.to_string(),
        name_key: None,
        gesture: gesture_ref,
        pattern,
        action,
        execute_on_match: false,
        hide_label: false,
        secured: false,
        disabled: !valid,
        draft: false,
        added_at: None,
    })
}

fn convert(raw: RawConfig) -> ImportResult {
    let mut notes = Vec::new();
    let mut stats = ImportStats::default();

    let mut gesture_points = HashMap::new();
    let mut gesture_lib_ids = HashMap::new();
    let mut gestures = Vec::new();

    for g in &raw.gestures {
        let sign = g.sign.trim();
        if sign.is_empty() || g.data.len() < 4 || g.data.len() % 2 != 0 {
            continue;
        }
        let gid = stable_id("g", &[sign]);
        gesture_points.insert(sign.to_string(), g.data.clone());
        gesture_lib_ids.insert(sign.to_string(), gid.clone());
        gestures.push(Gesture {
            id: gid,
            name: sign.to_string(),
            pattern: trace_pattern(&g.data),
        });
    }
    stats.gestures = gestures.len();

    let mut scopes = Vec::new();

    // Global scope
    let mut global_bindings = Vec::new();
    for item in &raw.match_global {
        if let Some(b) = convert_binding(item, "global", &gesture_points, &gesture_lib_ids, &mut notes, &mut stats) {
            global_bindings.push(b);
        }
    }

    // WheelEdge
    let edges = [
        ("Top", edge::TOP, raw.wheel_edge.top.as_ref()),
        ("Bottom", edge::BOTTOM, raw.wheel_edge.bottom.as_ref()),
        ("Left", edge::LEFT, raw.wheel_edge.left.as_ref()),
        ("Right", edge::RIGHT, raw.wheel_edge.right.as_ref()),
    ];
    for (edge_name, bit, entry_opt) in edges {
        let Some(entry) = entry_opt else { continue };
        let enabled = raw.wheel_edge.open && entry.valid.unwrap_or(false);
        let base = if entry.name.is_empty() { edge_name } else { entry.name.as_str() };
        let slots = [
            ("UpActions", PatternKey::Wheel(-1), "上滚", &entry.up_actions),
            ("DownActions", PatternKey::Wheel(1), "下滚", &entry.down_actions),
            ("PressActions", PatternKey::Mouse(MouseButton::Middle), "中键", &entry.press_actions),
        ];
        for (field, key, suffix, acts) in slots {
            if acts.is_empty() {
                continue;
            }
            let b_name = format!("边缘-{edge_name}-{base}({suffix})");
            let action = convert_actions(acts, &b_name, &mut notes);
            if enabled {
                stats.enabled += 1;
                stats.edges += 1;
            } else {
                stats.disabled += 1;
            }
            global_bindings.push(Binding {
                id: stable_id("mi-edge", &[edge_name, field]),
                name: b_name,
                name_key: None,
                gesture: None,
                pattern: vec![Step::Edge { edge: bit }, Step::Press { key }],
                action,
                execute_on_match: false,
                hide_label: false,
                secured: false,
                disabled: !enabled,
                draft: false,
                added_at: None,
            });
        }
    }

    // HotCorner
    let corners = [
        ("TopLeft", edge::LEFT_TOP, raw.hot_corner.top_left.as_ref()),
        ("TopRight", edge::RIGHT_TOP, raw.hot_corner.top_right.as_ref()),
        ("BottomLeft", edge::LEFT_BOTTOM, raw.hot_corner.bottom_left.as_ref()),
        ("BottomRight", edge::RIGHT_BOTTOM, raw.hot_corner.bottom_right.as_ref()),
    ];
    for (cname, bit, entry_opt) in corners {
        let Some(entry) = entry_opt else { continue };
        if entry.actions.is_empty() {
            continue;
        }
        let enabled = raw.hot_corner.open && entry.valid.unwrap_or(false);
        let base = if entry.name.is_empty() { cname } else { entry.name.as_str() };
        let b_name = format!("触发角-{cname}-{base}");
        let action = convert_actions(&entry.actions, &b_name, &mut notes);
        if enabled {
            stats.enabled += 1;
            stats.corners += 1;
        } else {
            stats.disabled += 1;
        }
        global_bindings.push(Binding {
            id: stable_id("mi-corner", &[cname]),
            name: b_name,
            name_key: None,
            gesture: None,
            pattern: vec![Step::Edge { edge: bit }],
            action,
            execute_on_match: false,
            hide_label: false,
            secured: false,
            disabled: !enabled,
            draft: false,
            added_at: None,
        });
    }

    scopes.push(Scope {
        id: "global".into(),
        name: "通用手势".into(),
        name_key: Some("builtin.scope.global".into()),
        kind: ScopeKind::Global,
        app: None,
        special: None,
        members: Vec::new(),
        icon: None,
        inherit_global: true,
        fullscreen_policy: Default::default(),
        disabled: false,
        disabled_buttons: Vec::new(),
        order: None,
        bindings: global_bindings,
    });

    // MatchCustom -> Group scopes
    for grp in &raw.match_custom {
        let mut bindings = Vec::new();
        for item in &grp.list {
            if let Some(b) = convert_binding(item, &grp.name, &gesture_points, &gesture_lib_ids, &mut notes, &mut stats) {
                bindings.push(b);
            }
        }
        scopes.push(Scope {
            id: stable_id("group", &[&grp.name]),
            name: grp.name.clone(),
            name_key: None,
            kind: ScopeKind::Group,
            app: None,
            special: None,
            members: grp.matches.iter().filter(|m| !m.is_empty()).map(|m| AppMatch::new(m.as_str())).collect(),
            icon: None,
            inherit_global: !grp.ignore_global,
            fullscreen_policy: Default::default(),
            disabled: false,
            disabled_buttons: Vec::new(),
            order: None,
            bindings,
        });
    }

    // Excludes -> disabled App scopes
    for exe in &raw.excludes {
        if exe.is_empty() {
            continue;
        }
        scopes.push(Scope {
            id: stable_id("exclude", &[&exe.to_ascii_lowercase()]),
            name: exe.clone(),
            name_key: None,
            kind: ScopeKind::App,
            app: Some(AppMatch::new(exe.as_str())),
            special: None,
            members: Vec::new(),
            icon: None,
            inherit_global: true,
            fullscreen_policy: Default::default(),
            disabled: true,
            disabled_buttons: Vec::new(),
            order: None,
            bindings: Vec::new(),
        });
        stats.excludes += 1;
    }
    stats.scopes = scopes.len();

    // Settings (defaults tailored to instant feedback without arrows or easter egg)
    let mut settings = Settings::default();
    let mg = &raw.mouse_gesture;
    let color = mg
        .draw_color
        .as_deref()
        .map(|c| if c.len() == 7 { format!("{c}FF") } else { c.to_string() })
        .unwrap_or_else(|| "#2D8CF0FF".into());
    settings.language = "zh-CN".into();
    settings.drag_timeout_ms = mg.timeout.unwrap_or(1000);
    settings.drag_timeout_hint = false;
    settings.min_stroke_px = mg.start_distance.unwrap_or(5);
    settings.pause_hotkey = "#({ESC})".into();
    settings.pause_on_fullscreen = raw.ignore_full_screen.unwrap_or(true);
    settings.show_tray = true;
    settings.scribble_bomb = false;
    settings.trail.show = mg.draw_trace.unwrap_or(false);
    settings.trail.width = mg.trace_width.unwrap_or(3.0);
    settings.trail.color_normal = color.clone();
    settings.label.show = mg.draw_result.unwrap_or(true);
    settings.label.arrows = false;
    settings.label.font_size = mg.font_size.unwrap_or(26).clamp(16, 96);
    settings.label.color_normal = color;
    settings.label.hold_ms = 0;

    let enabled_hotkeys: Vec<String> = raw
        .hotkeys
        .iter()
        .filter(|h| h.valid)
        .map(|h| format!("{} ({})", h.name, h.keys))
        .collect();
    if !enabled_hotkeys.is_empty() {
        notes.push(format!(
            "原 MouseInc 启用的全局热键（Mousetroke 仅管暂停热键 `Win+Esc`）：{}",
            enabled_hotkeys.join(", ")
        ));
    }

    ImportResult {
        config: Config {
            version: 1,
            gestures,
            scopes,
            settings,
            detached_gesture_refs: 0,
        },
        notes,
        stats,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_basic_mouseinc_json() {
        let sample = r##"{
            "IgnoreFullScreen": true,
            "Excludes": ["mstsc.exe"],
            "Gestures": [{"Sign": "UP", "Data": [0,100,0,0]}],
            "MatchGlobal": [
                {"Name": "复制", "Sign": "UP", "Valid": true, "Actions": [["SendKeys", "Ctrl+C"]]},
                {"Name": "滚轮上", "Sign": "WheelSwitchUp", "Valid": true, "Actions": [["SendKeys", "Ctrl+PgUp"]]}
            ],
            "WheelEdge": {
                "Open": true,
                "Left": {"Name": "音量", "Valid": true, "UpActions": [["SendKeys", "VolumeUp"]], "DownActions": [], "PressActions": []}
            },
            "MouseGesture": {"DrawColor": "#2D8CF0", "StartDistance": 5, "Timeout": 1000, "DrawTrace": false, "DrawResult": true, "FontSize": 26}
        }"##;
        let res = import_json(sample).expect("parse mouseinc sample");
        assert_eq!(res.stats.gestures, 1);
        assert_eq!(res.stats.excludes, 1);
        assert_eq!(res.stats.enabled, 3);
        assert_eq!(res.stats.skipped, 0);
        assert_eq!(res.stats.edges, 1);
        assert!(!res.config.settings.scribble_bomb);
        assert!(!res.config.settings.label.arrows);
        assert_eq!(res.config.settings.label.hold_ms, 0);
        // Round-trip through native serde schema
        let out = serde_json::to_string(&res.config).expect("serialize");
        let parsed: Config = serde_json::from_str(&out).expect("deserialize");
        assert_eq!(parsed.scopes.len(), 2);
    }

    #[test]
    fn p_gesture_matches_real_stroke() {
        let p_raw = [30, 100, 30, 0, 70, 0, 70, 50, 40, 50];
        let norm_trace = normalize_trace_points(&p_raw);
        let segs = [
            crate::recognizer::Segment { x: 0, y: -86 },
            crate::recognizer::Segment { x: 30, y: 0 },
            crate::recognizer::Segment { x: 0, y: 42 },
            crate::recognizer::Segment { x: -35, y: 0 },
        ];
        assert!(crate::recognizer::match_polyline(&norm_trace, &segs).is_some(), "P trace should match! norm={norm_trace:?}");

        // Arc P curve should match the normalized Shape template generated by trace_pattern(&p_raw)
        let pat = trace_pattern(&p_raw);
        let Step::Shape { templates } = &pat[1] else { panic!("expected Shape for P") };
        let tpl = crate::shape::decode(&templates[0]).expect("decode tpl");
        // Build a rounded arc P: straight up (30,100)->(30,0), then semicircle right & down to (30,50)
        let mut arc: Vec<(f64, f64)> = (0..=10).map(|i| (30.0, 100.0 - i as f64 * 10.0)).collect();
        for i in 1..=16 {
            let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * (i as f64 / 16.0);
            arc.push((30.0 + 25.0 * a.cos(), 25.0 + 25.0 * a.sin()));
        }
        let arc_norm = crate::shape::normalize(&arc).expect("normalize arc P");
        let sim = crate::shape::similarity(&arc_norm, &tpl);
        let threshold = crate::shape::acceptance_threshold(&tpl);
        println!("arc P vs MouseInc P shape similarity = {sim:.4} (accept >= {threshold:.4})");
        assert!(sim >= threshold, "arc P should match shape template! sim={sim} threshold={threshold}");
    }

    #[test]
    #[ignore]
    fn export_local_user_config() {
        let src = std::fs::read_to_string(r"D:\P\MouseInc\MouseInc.json").expect("read MouseInc.json");
        let res = import_json(&src).expect("import MouseInc.json");
        let out = serde_json::to_string_pretty(&res.config).expect("serialize config");
        std::fs::write(r"D:\P\mousetroke\data\config.json", out + "\n").expect("write config.json");
        println!(
            "EXPORTED: gestures={} scopes={} excludes={} enabled={} disabled={} skipped={} edges={} notes={}",
            res.stats.gestures, res.stats.scopes, res.stats.excludes,
            res.stats.enabled, res.stats.disabled, res.stats.skipped,
            res.stats.edges, res.notes.len()
        );
    }
}
// i18n:allow-end
