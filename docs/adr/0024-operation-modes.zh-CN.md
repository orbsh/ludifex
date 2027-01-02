# ADR-0024 —— 模态操作模式与虚拟键盘 HUD

状态：由 [ADR-0038](0038-arpg-moba-modes-aiming-and-teleport.zh-CN.md) 取代（2027-01-02：模式表 Arpg/Moba/God/Assets、MOBA 手动锁、Tab 双模式切换、建造为 MOBA 辅助模式）

## 背景

控制方案、相机锁定与视口锁定此前是彼此独立的开关（`mode rpg|rts|god`、F 键锁定热键、单独的 `camera viewport_lock/view_lock/character_lock` 配置、构建模式作为应用侧状态、以及固定三按钮的建造面板）。引擎接下来要有若干个完整的玩法模式（射击、RPG、RTS、建造、MOBA），需要一套类 Vim 的模态系统：切换模式即切换整套控制预设，辅模式可以叠加在主模式上，HUD 始终显示当前有效的按键。

## 决策

1. `MainMode = Shoot | Rpg | Rts | Build | Moba`，由 `ludifex-bevy` 的 `LudifexModes` 资源持有。每个主模式拥有一套 `ModePreset`（控制方案、相机模式、viewport_lock、view_lock、character_lock、可选视距）；旧锁定状态由当前模式推导，不再在 UI 中单独配置（移除 F 键锁定热键与锁定按钮；底层控制台相机命令仅保留作调试）。
2. `default` 可配置；任意非默认主模式下 `Esc` 回到默认模式；`Tab` 在已启用的模式间循环。模式可以被禁用（`mode disable <m>`），但默认模式不可禁用。
3. 辅模式（`AuxMode::Melee`、`AuxMode::Shoot`）在主模式允许时可叠加在主模式上（RPG 允许格斗与射击）；切换主模式会清空辅模式。辅模式目前是已加载状态 + 表现钩子（射击辅模式切准星光标），战斗行为在后续玩法模块落地。
4. 应用的建造流程是一个主模式：进入 `Build` 打开建造状态，离开即退出（方案几何保留）。建造模式的居中按钮被移除；中下部虚拟键盘 HUD（`hud_keys.rs`）只显示当前模式/建造阶段有效的按键，键帽标注键位并配简短说明。
5. 后续方向记录：射击模式深化、植被、统一 UI/操作提示、资产管理；操作模式优先。

## 为什么不

- 每个视图各自维护锁定开关：为了得到一个模式让用户配置「角色锁定 + 视角锁定 + 视口锁定」，是把实现轴泄漏给玩法。
- 用应用侧单一巨型状态枚举装下所有工具：模式是玩法、UI、建造共享的平台概念，玩法模块还需要查询并叠加辅模式。
- 保留居中按钮：它与键盘操作重复，且不告诉玩家「下一步能做什么」；虚拟键盘用上下文驱动的按键提示取代它。

## 后果

- `LudifexPlugin` 初始化 `LudifexModes`；模式变化时 `apply_mode_preset` 推导相机字段。模式切换与应用 `BuildState` 同步。
- 控制台：`mode [shoot|rpg|rts|build|moba]`、`mode default <m>`、`mode disable|enable <m>`、`mode aux <melee|shoot|clear>`。
- 测试覆盖解析/预设、默认与禁用规则、辅模式合法性以及 HUD 建造菜单按键。
