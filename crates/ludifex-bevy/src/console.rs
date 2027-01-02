//! Command console, config/debug selection and render settings shared by the
//! help overlay and the `:` command line. The parser is pure and runs headless
//! in tests; the app only forwards text lines and renders the output.

use bevy::ecs::prelude::Resource;
use ludifex_op::NodeId;
use ludifex_world::{Command, SculptMode, TreeId, World, apply, chunk_coords, chunk_from_coords};

use crate::{
    AuxMode, CameraMode, LudifexCamera, LudifexCharacters, LudifexModes, MainMode, SculptTool,
    set_flight_mode,
};

/// Tabs in the `?` help overlay; each config tab exposes commands as buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTab {
    Keys,
    Camera,
    Render,
    Sculpt,
    Extensions,
}

impl HelpTab {
    pub const ALL: [HelpTab; 5] = [
        HelpTab::Keys,
        HelpTab::Camera,
        HelpTab::Render,
        HelpTab::Sculpt,
        HelpTab::Extensions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HelpTab::Keys => "Keys",
            HelpTab::Camera => "Camera",
            HelpTab::Render => "Render",
            HelpTab::Sculpt => "Sculpt",
            HelpTab::Extensions => "Extensions",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "keys" | "keyboard" => Some(HelpTab::Keys),
            "camera" | "view" => Some(HelpTab::Camera),
            "render" | "renderer" | "light" => Some(HelpTab::Render),
            "sculpt" | "terrain" | "tool" => Some(HelpTab::Sculpt),
            "extensions" | "ext" => Some(HelpTab::Extensions),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> Self {
        let index = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(index + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Debug selection: chunks, trees or nodes; used by `inspect` and future
/// object-scoped debug commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Chunk(ludifex_world::ChunkId),
    Tree(TreeId),
    Node { tree: TreeId, node: NodeId },
}

impl Selection {
    pub fn label(&self) -> String {
        match self {
            Selection::Chunk(chunk) => {
                let (x, z) = chunk_coords(*chunk);
                format!("chunk <{x}, {z}>")
            }
            Selection::Tree(tree) => format!("tree {}", tree.0),
            Selection::Node { tree, node } => format!("node {}/{}", tree.0, node.0),
        }
    }
}

/// Console and help-overlay state. `revision` bumps on accepted command lines
/// and UI actions, not on typing, so the view rebuilds on changes only.
#[derive(Resource, Debug, Clone)]
pub struct LudifexConsole {
    pub open: bool,
    pub input: String,
    pub output: Vec<String>,
    pub help_open: bool,
    pub tab: HelpTab,
    pub selected: Option<Selection>,
    /// Selected character ids: Embodied always holds the protagonist, Command any set.
    pub selected_characters: Vec<u32>,
    pub revision: u64,
}

impl Default for LudifexConsole {
    fn default() -> Self {
        Self {
            open: false,
            input: String::new(),
            output: vec![
                "command console: type a command and press Enter; `help` lists commands"
                    .to_string(),
            ],
            help_open: false,
            tab: HelpTab::Keys,
            selected: None,
            selected_characters: Vec::new(),
            revision: 0,
        }
    }
}

impl LudifexConsole {
    pub fn log(&mut self, line: impl Into<String>) {
        self.output.push(line.into());
        if self.output.len() > 120 {
            let drop = self.output.len() - 120;
            self.output.drain(0..drop);
        }
    }

    pub fn tail(&self, count: usize) -> Vec<String> {
        let start = self.output.len().saturating_sub(count);
        self.output[start..].to_vec()
    }
}

/// Rendering knobs editable from the console and the Render config tab.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct LudifexRenderSettings {
    pub sun_illuminance: f32,
    pub ambient_brightness: f32,
    pub fog_start: f32,
    pub fog_end: f32,
}

impl Default for LudifexRenderSettings {
    fn default() -> Self {
        Self {
            sun_illuminance: 2_600.0,
            ambient_brightness: 2_200.0,
            fog_start: 80.0,
            fog_end: 320.0,
        }
    }
}

/// When true the world input readers (movement, sculpt keys, picking) ignore
/// keys and buttons because a UI surface owns the input.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LudifexInputCapture(pub bool);

/// Which custom pointer shape the window draws. `Auto` chooses from the active
/// control/build mode (ground cross for build tools, geometric arrow for
/// selection/RTS, HUD reticle for locked first person); explicit modes let the
/// same pointer layer show ability cursors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PointerMode {
    #[default]
    Auto,
    Arrow,
    Shoot,
    Grab,
}

impl PointerMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "arrow" | "select" | "pointer" => Some(Self::Arrow),
            "shoot" | "crosshair" | "aim" => Some(Self::Shoot),
            "grab" | "telekinesis" | "ring" => Some(Self::Grab),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Arrow => "arrow",
            Self::Shoot => "shoot",
            Self::Grab => "grab",
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LudifexPointerMode(pub PointerMode);

/// Everything a console line can read or mutate.
pub struct ConsoleContext<'a> {
    pub world: &'a mut World,
    pub camera: &'a mut LudifexCamera,
    pub tool: &'a mut SculptTool,
    pub render: &'a mut LudifexRenderSettings,
    pub characters: &'a LudifexCharacters,
    pub console: &'a mut LudifexConsole,
    pub pointer: &'a mut LudifexPointerMode,
    pub modes: &'a mut LudifexModes,
}

const HELP_TEXT: &str = "commands: help | mark [name] | mark list | mark remove <name> | teleport <name|history-index|array <id|name>> | tp history | array add|list|remove|teleport | airdrop <x> <z> | building add|list|remove | sniper reveal [deg] | mode [embodied|observer|command|god|assets|build|lock on|off|default <m>|disable <m>|enable <m>|aux <melee|aim|build>|aux clear] | cursor auto|arrow|shoot|grab | select chunk <x> <z> | select tree <id> | select node <tree> <node> | select character <id>... | select all | select clear | inspect | camera mode roam|fly | camera eye <h> | camera distance <d> | camera orbit <d> | camera pitch <deg> | camera invert_y on|off | tool mode raise|lower|smooth|flatten | tool radius <r> | tool strength <s> | sculpt <mode> <x> <z> <radius> <strength> | sun <lux> | ambient <v> | fog <start> <end> | journal [n] | dirty | ui help [tab] | ui tab keys|camera|render|sculpt|extensions | ui close | ext | clear";

/// Executes one command line, logs the echo and reply to the console and
/// returns the reply. Empty lines do nothing.
pub fn execute_console_line(ctx: &mut ConsoleContext<'_>, line: &str) -> String {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let reply = dispatch(ctx, trimmed);
    ctx.console.output.push(format!("> {trimmed}"));
    if !reply.is_empty() {
        ctx.console.log(reply.clone());
    }
    if ctx.console.output.len() > 120 {
        let drop = ctx.console.output.len() - 120;
        ctx.console.output.drain(0..drop);
    }
    ctx.console.revision = ctx.console.revision.wrapping_add(1);
    reply
}

fn dispatch(ctx: &mut ConsoleContext<'_>, line: &str) -> String {
    let parts: Vec<&str> = line.split_whitespace().collect();
    match parts.first().copied().unwrap_or("") {
        "help" | "?" => HELP_TEXT.to_string(),
        "clear" => {
            ctx.console.output.clear();
            String::new()
        }
        "ext" | "extensions" => {
            "logic extensions: wasm (built-in sandboxed host, fuel-limited) + induction-style resident stdio child (ProcessLogicHost); both read the snapshot and emit command envelopes on the command bus".to_string()
        }
        "mode" | "control" => command_mode(ctx, &parts[1..]),
        "select" => command_select(ctx, &parts[1..]),
        "inspect" => command_inspect(ctx),
        "cursor" | "pointer" => command_cursor(ctx, &parts[1..]),
        "camera" => command_camera(ctx, &parts[1..]),
        "tool" => command_tool(ctx, &parts[1..]),
        "sculpt" => command_sculpt(ctx, &parts[1..]),
        "sun" => {
            let Some(value) = parse_f32(parts.get(1)) else {
                return "usage: sun <illuminance>".to_string();
            };
            ctx.render.sun_illuminance = value.clamp(100.0, 30_000.0);
            format!("sun illuminance = {}", ctx.render.sun_illuminance)
        }
        "ambient" => {
            let Some(value) = parse_f32(parts.get(1)) else {
                return "usage: ambient <brightness>".to_string();
            };
            ctx.render.ambient_brightness = value.clamp(0.0, 5_000.0);
            format!("ambient brightness = {}", ctx.render.ambient_brightness)
        }
        "fog" => {
            let (Some(start), Some(end)) = (parse_f32(parts.get(1)), parse_f32(parts.get(2))) else {
                return "usage: fog <start> <end>".to_string();
            };
            let start = start.max(0.0);
            let end = end.max(start + 1.0);
            ctx.render.fog_start = start;
            ctx.render.fog_end = end;
            format!("fog = {start}..{end}")
        }
        "journal" => {
            let count = parts
                .get(1)
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(5);
            let journal = ctx.world.journal();
            let start = journal.len().saturating_sub(count);
            let rows: Vec<String> = journal[start..]
                .iter()
                .map(|envelope| format!("{:?}", envelope.command))
                .collect();
            format!("journal ({} rows): {}", journal.len(), rows.join(" | "))
        }
        "dirty" => {
            let dirty = ctx.world.dirty_chunks();
            let labels: Vec<String> = dirty
                .iter()
                .take(24)
                .map(|chunk| {
                    let (x, z) = chunk_coords(*chunk);
                    format!("{x}/{z}")
                })
                .collect();
            format!("dirty chunks ({}): {}", dirty.len(), labels.join(", "))
        }
        "ui" => command_ui(ctx, &parts[1..]),
        other => format!("unknown command `{other}`; type `help`"),
    }
}

fn apply_preset_now(ctx: &mut ConsoleContext<'_>) {
    let preset = ctx.modes.preset();
    ctx.camera.control = preset.control;
    ctx.camera.rig = ctx.modes.camera_rig();
    ctx.camera.mode = preset.camera_mode;
    ctx.camera.topdown_follow = preset.topdown_follow;
    ctx.camera.selection_locked = preset.selection_locked;
    if let Some(distance) = preset.view_distance {
        ctx.camera.view_distance = distance;
    }
    if ctx.camera.selection_locked {
        let protagonist = ctx.characters.protagonist().unwrap_or(0);
        ctx.console.selected_characters = vec![protagonist];
    }
}

fn command_mode(ctx: &mut ConsoleContext<'_>, args: &[&str]) -> String {
    let Some(first) = args.first().copied() else {
        let aux: Vec<&str> = ctx.modes.aux.iter().map(|a| a.id()).collect();
        return format!(
            "mode = {} | default = {} | aux = {}",
            ctx.modes.main.id(),
            ctx.modes.default.id(),
            if aux.is_empty() {
                "none".to_string()
            } else {
                aux.join(",")
            }
        );
    };
    match first {
        "default" => {
            let Some(mode) = args.get(1).and_then(|name| MainMode::parse(name)) else {
                return format!("default mode = {}", ctx.modes.default.id());
            };
            match ctx.modes.set_default(mode) {
                Ok(()) => format!("default mode = {}", mode.id()),
                Err(error) => error,
            }
        }
        "disable" => {
            let Some(mode) = args.get(1).and_then(|name| MainMode::parse(name)) else {
                return "usage: mode disable embodied|observer|god|assets".to_string();
            };
            match ctx.modes.disable(mode) {
                Ok(()) => {
                    apply_preset_now(ctx);
                    format!("mode `{}` disabled", mode.id())
                }
                Err(error) => error,
            }
        }
        "enable" => {
            let Some(mode) = args.get(1).and_then(|name| MainMode::parse(name)) else {
                return "usage: mode enable embodied|observer|god|assets".to_string();
            };
            ctx.modes.enable(mode);
            format!("mode `{}` enabled", mode.id())
        }
        "aux" => {
            let Some(name) = args.get(1).copied() else {
                let aux: Vec<&str> = ctx.modes.aux.iter().map(|a| a.id()).collect();
                return if aux.is_empty() {
                    format!("aux modes in {} = none", ctx.modes.main.id())
                } else {
                    format!("aux modes in {} = {}", ctx.modes.main.id(), aux.join(","))
                };
            };
            if name == "clear" || name == "none" {
                ctx.modes.clear_aux();
                apply_preset_now(ctx);
                return "aux modes cleared".to_string();
            }
            let Some(aux) = AuxMode::parse(name) else {
                return "usage: mode aux melee|aim|build|clear".to_string();
            };
            match ctx.modes.toggle_aux(aux) {
                Ok(loaded) => {
                    apply_preset_now(ctx);
                    format!(
                        "aux `{}` {}",
                        aux.id(),
                        if loaded { "loaded" } else { "unloaded" }
                    )
                }
                Err(error) => error,
            }
        }
        "lock" => {
            let Some(value) = args.get(1).copied() else {
                return format!(
                    "observer viewport lock = {} (usage: mode lock on|off)",
                    if ctx.modes.observer_lock { "on" } else { "off" }
                );
            };
            let locked = match value {
                "on" => true,
                "off" => false,
                _ => return "usage: mode lock on|off".to_string(),
            };
            if ctx.modes.main != MainMode::Observer {
                return format!(
                    "mode lock applies to Observer (current mode = {})",
                    ctx.modes.main.id()
                );
            }
            let changed = ctx.modes.set_observer_lock(locked);
            apply_preset_now(ctx);
            if changed {
                format!(
                    "observer viewport lock = {} ({})",
                    if locked { "on" } else { "off" },
                    if locked {
                        "Embodied-style follower camera, selection locked"
                    } else {
                        "Command: free pan, selection free"
                    }
                )
            } else {
                format!(
                    "observer viewport lock = {} (unchanged)",
                    if locked { "on" } else { "off" }
                )
            }
        }
        "command" | "rts" | "指挥" => {
            if let Err(error) = ctx.modes.set_main(MainMode::Observer) {
                return error;
            }
            ctx.modes.set_observer_lock(false);
            apply_preset_now(ctx);
            "mode = observer (Command: viewport unlocked, free pan, multi-select)".to_string()
        }
        "build" => {
            if ctx.modes.main != MainMode::Observer
                && let Err(error) = ctx.modes.set_main(MainMode::Observer)
            {
                return error;
            }
            match ctx.modes.set_aux(AuxMode::Build, true) {
                Ok(()) => {
                    apply_preset_now(ctx);
                    "mode = observer + aux build (build is Observer auxiliary mode; `mode aux build` unloads it)".to_string()
                }
                Err(error) => error,
            }
        }
        name => {
            let Some(mode) = MainMode::parse(name) else {
                return "usage: mode embodied|observer|command|god|assets|build | mode lock on|off | mode default <mode> | mode disable|enable <mode> | mode aux <melee|aim|build|clear>".to_string();
            };
            match ctx.modes.set_main(mode) {
                Ok(()) => {
                    apply_preset_now(ctx);
                    format!(
                        "mode = {} (default {}, controls derived from preset)",
                        mode.id(),
                        ctx.modes.default.id()
                    )
                }
                Err(error) => error,
            }
        }
    }
}

fn command_select(ctx: &mut ConsoleContext<'_>, args: &[&str]) -> String {
    match args.first().copied() {
        Some("clear") | Some("none") | None => {
            ctx.console.selected = None;
            if ctx.camera.selection_locked {
                let protagonist = ctx.characters.protagonist().unwrap_or(0);
                ctx.console.selected_characters = vec![protagonist];
                return format!(
                    "mode {} locks selection to protagonist {protagonist} (switch to `mode command` for multi-select)",
                    ctx.modes.main.id()
                );
            }
            ctx.console.selected_characters.clear();
            "selection cleared".to_string()
        }
        Some("all") => {
            if ctx.camera.selection_locked {
                let protagonist = ctx.characters.protagonist().unwrap_or(0);
                ctx.console.selected_characters = vec![protagonist];
                return format!(
                    "mode {} locks selection to protagonist {protagonist} (switch to `mode command` for multi-select)",
                    ctx.modes.main.id()
                );
            }
            ctx.console.selected = None;
            ctx.console.selected_characters =
                ctx.characters.characters.iter().map(|c| c.id).collect();
            format!("selected characters {:?}", ctx.console.selected_characters)
        }
        Some("character") | Some("characters") | Some("chars") | Some("char") => {
            if ctx.camera.selection_locked {
                let protagonist = ctx.characters.protagonist().unwrap_or(0);
                ctx.console.selected_characters = vec![protagonist];
                return format!(
                    "mode {} locks selection to protagonist {protagonist}; switch with `mode command` to multi-select",
                    ctx.modes.main.id()
                );
            }
            let mut ids = Vec::new();
            for arg in &args[1..] {
                let Some(id) = arg.parse::<u32>().ok() else {
                    return "usage: select character <id>...".to_string();
                };
                if !ctx.characters.contains(id) {
                    return format!("character {id} does not exist");
                }
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            if ids.is_empty() {
                return "usage: select character <id>...".to_string();
            }
            ctx.console.selected = None;
            ctx.console.selected_characters = ids;
            format!("selected characters {:?}", ctx.console.selected_characters)
        }
        Some("chunk") => {
            let (Some(x), Some(z)) = (
                args.get(1).and_then(|v| v.parse::<i32>().ok()),
                args.get(2).and_then(|v| v.parse::<i32>().ok()),
            ) else {
                return "usage: select chunk <x> <z>".to_string();
            };
            let chunk = chunk_from_coords(x, z);
            if let Some(map) = ctx.world.heightmap()
                && !map.contains_chunk(chunk)
            {
                return format!("chunk <{x}, {z}> is outside the heightfield map");
            }
            ctx.console.selected = Some(Selection::Chunk(chunk));
            format!("selected chunk <{x}, {z}>")
        }
        Some("tree") => {
            let Some(id) = args.get(1).and_then(|v| v.parse::<u64>().ok()) else {
                return "usage: select tree <id>".to_string();
            };
            let tree = TreeId(id);
            if ctx.world.tree(tree).is_none() {
                return format!("tree {id} does not exist");
            }
            ctx.console.selected = Some(Selection::Tree(tree));
            format!("selected tree {id}")
        }
        Some("node") => {
            let (Some(tree), Some(node)) = (
                args.get(1).and_then(|v| v.parse::<u64>().ok()),
                args.get(2).and_then(|v| v.parse::<u64>().ok()),
            ) else {
                return "usage: select node <tree> <node>".to_string();
            };
            let tree = TreeId(tree);
            let node = NodeId(node);
            if ctx.world.tree(tree).is_none() {
                return format!("tree {} does not exist", tree.0);
            }
            ctx.console.selected = Some(Selection::Node { tree, node });
            format!("selected node {}/{}", tree.0, node.0)
        }
        Some(other) => format!("unknown select target `{other}`"),
    }
}

fn command_inspect(ctx: &mut ConsoleContext<'_>) -> String {
    if let Some(selection) = ctx.console.selected {
        return inspect_selection(ctx, selection);
    }
    if !ctx.console.selected_characters.is_empty() && !ctx.camera.selection_locked {
        let rows: Vec<String> = ctx
            .console
            .selected_characters
            .iter()
            .map(|id| match ctx.characters.get(*id) {
                Some(character) => {
                    format!(
                        "{} ({}){}",
                        character.id,
                        character.name,
                        if character.can_fly { " can fly" } else { "" }
                    )
                }
                None => format!("{id} (missing)"),
            })
            .collect();
        return format!(
            "selected characters {}: {}",
            ctx.console.selected_characters.len(),
            rows.join(", ")
        );
    }
    if let Some(id) = ctx.console.selected_characters.first() {
        return match ctx.characters.get(*id) {
            Some(character) => format!(
                "protagonist {} ({}) in {:?} mode{}",
                character.id,
                character.name,
                ctx.camera.control,
                if character.can_fly { " (can fly)" } else { "" }
            ),
            None => format!("character {id} (not registered)"),
        };
    }
    "nothing selected; use `select chunk <x> <z>`, `select tree <id>`, `select node <tree> <node>` or `select character <id>...`".to_string()
}

fn inspect_selection(ctx: &mut ConsoleContext<'_>, selection: Selection) -> String {
    match selection {
        Selection::Chunk(chunk) => {
            let (cx, cz) = chunk_coords(chunk);
            let center_x = cx as f32 * 16.0 + 8.0;
            let center_z = cz as f32 * 16.0 + 8.0;
            let height = ctx
                .world
                .heightmap()
                .map(|map| format!("{:.2}", map.height_at(center_x, center_z)))
                .unwrap_or_else(|| "no heightmap".to_string());
            let voxels = ctx
                .world
                .chunk_voxels(chunk)
                .map(|chunk| {
                    let mut count = 0;
                    for y in 0..chunk.dims[1] {
                        for z in 0..chunk.dims[2] {
                            for x in 0..chunk.dims[0] {
                                count += usize::from(chunk.is_solid(x, y, z));
                            }
                        }
                    }
                    format!("{count} voxels")
                })
                .unwrap_or_else(|| "no voxels".to_string());
            format!(
                "chunk <{cx}, {cz}> origin ({}, 0, {}) centre-height {height} {voxels}",
                cx * 16,
                cz * 16
            )
        }
        Selection::Tree(tree) => {
            let Some(info) = ctx.world.tree(tree) else {
                return "selected tree no longer exists".to_string();
            };
            format!(
                "tree {} kind {:?} mode {:?} nodes {} anchors {}",
                tree.0,
                info.kind(),
                info.mode(),
                info.dag().nodes().count(),
                info.anchors().count()
            )
        }
        Selection::Node { tree, node } => {
            let Some(info) = ctx.world.tree(tree) else {
                return "selected tree no longer exists".to_string();
            };
            match info.dag().node(node) {
                Some(node_info) => format!(
                    "node {}/{} op {:?} anchors {}",
                    tree.0,
                    node.0,
                    node_info.op(),
                    info.anchors().count()
                ),
                None => format!("node {}/{} does not exist", tree.0, node.0),
            }
        }
    }
}

fn command_cursor(ctx: &mut ConsoleContext<'_>, args: &[&str]) -> String {
    let Some(mode) = args.first().and_then(|value| PointerMode::parse(value)) else {
        return "usage: cursor auto|arrow|shoot|grab".to_string();
    };
    ctx.pointer.0 = mode;
    format!("pointer mode = {}", mode.name())
}

fn command_camera(ctx: &mut ConsoleContext<'_>, args: &[&str]) -> String {
    match args.first().copied() {
        Some("mode") | Some("flight") => {
            match args.get(1).copied().map(str::to_ascii_lowercase).as_deref() {
                Some("roam") | Some("ground") => {
                    match set_flight_mode(ctx.camera, ctx.characters, ctx.console, CameraMode::Roam)
                    {
                        Ok(()) => "camera mode = roam".to_string(),
                        Err(error) => error,
                    }
                }
                Some("fly") | Some("flight") => {
                    match set_flight_mode(ctx.camera, ctx.characters, ctx.console, CameraMode::Fly)
                    {
                        Ok(()) => "camera mode = fly".to_string(),
                        Err(error) => error,
                    }
                }
                _ => "usage: camera mode roam|fly".to_string(),
            }
        }
        Some("eye") => {
            let Some(value) = parse_f32(args.get(1)) else {
                return "usage: camera eye <height>".to_string();
            };
            ctx.camera.eye_height = value.clamp(0.2, 20.0);
            format!("camera eye height = {}", ctx.camera.eye_height)
        }
        Some("view_distance") | Some("distance") => {
            let Some(value) = parse_f32(args.get(1)) else {
                return "usage: camera distance <d>".to_string();
            };
            ctx.camera.view_distance = value.clamp(0.0, 40.0);
            format!("camera view distance = {}", ctx.camera.view_distance)
        }
        Some("invert_y") | Some("natural_look") => {
            let Some(value) = parse_on_off(args.get(1)) else {
                return "usage: camera invert_y on|off   (on = Y-axis inverted / cannon style; off = natural)".to_string();
            };
            ctx.camera.invert_y = value;
            format!("camera invert_y = {value}")
        }
        Some("orbit") | Some("topdown") => {
            let Some(value) = parse_f32(args.get(1)) else {
                return "usage: camera orbit <d>".to_string();
            };
            ctx.camera.topdown_distance =
                value.clamp(crate::MIN_TOPDOWN_DISTANCE, crate::MAX_TOPDOWN_DISTANCE);
            format!("camera topdown distance = {}", ctx.camera.topdown_distance)
        }
        Some("pitch") | Some("tilt") => {
            let Some(value) = parse_f32(args.get(1)) else {
                return "usage: camera pitch <degrees>".to_string();
            };
            let radians =
                (value.to_radians()).clamp(crate::MIN_TOPDOWN_PITCH, crate::MAX_TOPDOWN_PITCH);
            ctx.camera.topdown_pitch = radians;
            format!(
                "camera topdown pitch = {:.1} deg below horizon",
                radians.to_degrees()
            )
        }
        _ => format!(
            "camera rig {:?} mode {:?} control {:?} eye {:?} distance {} topdown orbit {} pitch {:.1} deg focus ({:.1}, {:.1}) follow {} selection_locked {}",
            ctx.camera.rig,
            ctx.camera.mode,
            ctx.camera.control,
            ctx.camera.eye_height,
            ctx.camera.view_distance,
            ctx.camera.topdown_distance,
            ctx.camera.topdown_pitch.to_degrees(),
            ctx.camera.topdown_focus[0],
            ctx.camera.topdown_focus[1],
            ctx.camera.topdown_follow,
            ctx.camera.selection_locked
        ),
    }
}

fn command_tool(ctx: &mut ConsoleContext<'_>, args: &[&str]) -> String {
    match args.first().copied() {
        Some("mode") => match parse_sculpt_mode(args.get(1)) {
            Some(mode) => {
                ctx.tool.mode = mode;
                format!("sculpt tool mode = {mode:?}")
            }
            None => "usage: tool mode raise|lower|smooth|flatten".to_string(),
        },
        Some("radius") => {
            let Some(value) = parse_f32(args.get(1)) else {
                return "usage: tool radius <r>".to_string();
            };
            ctx.tool.radius = value.clamp(0.5, 32.0) as f64;
            format!("sculpt tool radius = {}", ctx.tool.radius)
        }
        Some("strength") => {
            let Some(value) = parse_f32(args.get(1)) else {
                return "usage: tool strength <s>".to_string();
            };
            ctx.tool.strength = value.clamp(0.01, 8.0);
            format!("sculpt tool strength = {}", ctx.tool.strength)
        }
        _ => format!(
            "sculpt tool mode {:?} radius {} strength {}",
            ctx.tool.mode, ctx.tool.radius, ctx.tool.strength
        ),
    }
}

fn command_sculpt(ctx: &mut ConsoleContext<'_>, args: &[&str]) -> String {
    let Some(mode) = parse_sculpt_mode(args.first()) else {
        return "usage: sculpt <raise|lower|smooth|flatten> <x> <z> <radius> <strength>"
            .to_string();
    };
    let (Some(x), Some(z), Some(radius), Some(strength)) = (
        parse_f32(args.get(1)),
        parse_f32(args.get(2)),
        parse_f32(args.get(3)),
        parse_f32(args.get(4)),
    ) else {
        return "usage: sculpt <mode> <x> <z> <radius> <strength>".to_string();
    };
    match apply(
        ctx.world,
        Command::SculptTerrain {
            center: [x as f64, z as f64],
            radius: radius as f64,
            strength,
            mode,
        },
    ) {
        Ok(ludifex_world::CommandOutcome::TerrainSculpted(chunks)) => {
            format!(
                "sculpt {mode:?} at ({x}, {z}) touched {} chunks",
                chunks.len()
            )
        }
        Ok(other) => format!("sculpt outcome {other:?}"),
        Err(error) => format!("sculpt refused: {error}"),
    }
}

fn command_ui(ctx: &mut ConsoleContext<'_>, args: &[&str]) -> String {
    match args.first().copied() {
        Some("open") | Some("help") => {
            ctx.console.help_open = true;
            if let Some(tab) = args.get(1).and_then(|name| HelpTab::parse(name)) {
                ctx.console.tab = tab;
            }
            format!("help open ({:?})", ctx.console.tab)
        }
        Some("close") => {
            ctx.console.help_open = false;
            ctx.console.open = false;
            "closed".to_string()
        }
        Some("tab") => {
            if let Some(tab) = args.get(1).and_then(|name| HelpTab::parse(name)) {
                ctx.console.tab = tab;
                ctx.console.help_open = true;
                format!("help tab = {:?}", ctx.console.tab)
            } else {
                "usage: ui tab keys|camera|render|sculpt|extensions".to_string()
            }
        }
        _ => "usage: ui help [tab] | ui tab <name> | ui close".to_string(),
    }
}

fn parse_on_off(value: Option<&&str>) -> Option<bool> {
    match value?.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Some(true),
        "off" | "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

fn parse_f32(value: Option<&&str>) -> Option<f32> {
    value?
        .parse::<f32>()
        .ok()
        .filter(|number| number.is_finite())
}

fn parse_sculpt_mode(value: Option<&&str>) -> Option<SculptMode> {
    match value?.to_ascii_lowercase().as_str() {
        "raise" | "up" => Some(SculptMode::Raise),
        "lower" | "down" => Some(SculptMode::Lower),
        "smooth" => Some(SculptMode::Smooth),
        "flatten" | "flat" => Some(SculptMode::Flatten),
        _ => None,
    }
}
