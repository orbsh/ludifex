# 0013 —— 统一 F 键锁定热键、上帝/游戏模式规则与锁定 HUD

> **语言：** [英文（主）](0013-lock-hotkeys-and-hud.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

此前锁定是零散控制（F 切漫游/飞行，视角/视口锁定在 Camera 标签和控制台里）。现在要收到一个键上用修饰键区分，按上帝/游戏模式执行规则，并在 top-center 显示锁定状态图形。

## 决定

1. **单键组合**（`handle_ui_keys`，`crates/ludifex-app/src/ui.rs`，排在 `InputSystems` 之后，保证 `ButtonInput<KeyCode>` 已反映按住的修饰键）：
   - `F` —— 切视角锁定（相机 yaw/pitch 钉住）。
   - `Alt+F` —— 切视口锁定（主角锚点跟随逻辑焦点）。
   - `Ctrl+F` —— 切角色锁定（选择固定到主角）。
   - `Ctrl+Shift+F` —— 切飞行/地面（`CameraMode::{Fly, Roam}`）。
   成功或拒绝的结果都写入控制台输出并递增 `LudifexConsole.revision`。
2. **上帝/游戏规则**（`ludifex-bevy` 里的 `toggle_lock`、`set_character_lock`、`set_flight_mode`；热键和控制台共用）：
   - `ControlMode::God`（`mode god` / "edit"/"free"）：四个切换全部允许；进入上帝模式设 `viewport_lock=false`、`view_lock=false`、`character_lock=false`、`mode=Fly`。
   - 游戏模式：RTS 不允许切换角色锁定（保持自由多选）；RPG 允许切换角色锁定（解锁后选择命令可选自由集合；打开则吸附到主角）。视角/视口锁定在所有模式都可自由切换。
   - 游戏模式飞行/地面：切到 `Fly` 要求所有生效的选中单位（选择为空且角色锁定时取主角）都有 `CharacterInfo.can_fly`；切回地面总是允许。空选择拒绝。RTS 用当前多选；RPG 用锁定的主角/主角默认值。演示地图中 `Hero` 与 `Tess` 能飞，`Mira`、`Bran` 只能在地面。
   - `CharacterInfo` 加 `can_fly: bool`；`LudifexCamera` 加 `character_lock: bool`（默认 true）。选择命令与 `inspect` 按 `character_lock` 判断；控制台 `camera character_lock on|off` 与 `camera flight|mode ground|roam|fly` 走同一规则。
3. **top-center 锁定 HUD**（`crates/ludifex-app/src/lock_hud.rs`，`LudifexLockHudPlugin`）：绝对定位 top-center 176 px 组件，启动时用 SDF 过程生成 RGBA 贴图（象牙白填充 + 深色描边，抗锯齿，激活时才显示）：
   - 正中间：眼（杏仁轮廓 + 瞳孔）= 锁视角（后由 ADR-0014 改为小十字准星、58 px 顶栏小 HUD 并加大层间距）；
   - 外一层：方形环 = 锁视口；
   - 再外层：圆环 = 锁角色；
   - 最外层：抽象翅膀 = 飞行模式；每侧三条横线，上长下短（倒梯形轮廓），外端斜切，不画翼膜。
   `sync_lock_hud` 按 `LudifexCamera` 状态显示各 `LockLayer`；`GlobalZIndex(120)` 让它在帮助浮层暗幕之上。

## 后果

- 测试：`ludifex-bevy` console 7 个（新增 `lock_toggles_follow_god_rts_and_unit_flight_rules`、`console_mode_god_and_lock_commands_follow_rules`）；`ludifex-app` 6 个（新增锁定 HUD 生成/SDF/显示层测试）；gate 全绿。
- `camera view_lock` / `camera viewport_lock` 控制台设值仍是直接开关（无游戏规则限制）；角色/飞行命令走规则函数。`mode god` 是对所有切换的兜底出口。
- HUD 贴图启动时生成；尚未在有显示器的会话里截图验证实际窗口渲染（单元测试验证 SDF 中心/边缘、层生成与可见性映射）。
