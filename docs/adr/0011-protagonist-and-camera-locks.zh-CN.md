# 0011 —— 主角模型、RPG/RTS 控制模式与可配置相机锁定

> **语言：** [英文（主）](0011-protagonist-and-camera-locks.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

窗口应用此前没有可见的主角模型：相机就是玩家本身；控制只有固定的第一人称/飞行一套。设计 wiki 记录了两件事要分开：RPG 固定一个主角，RTS 可以选任意数量任意角色；相机设置（锁定角色、锁定视角、第一/第三人称）是配置项而非写死模式。

## 决定

1. **可见主角与同伴。** 应用生成四个低多边形角色（`Hero` 主角 id 0，另有 `Mira`、`Bran`、`Tess`）：圆柱身体/手臂、球头、锥帽，每人有自己的衣帽颜色。`CharacterActor` 标记根实体；`SelectionRing` 子圆盘高亮被选中的角色。角色登记在 `LudifexCharacters`（`CharacterInfo { id, name, protagonist }`）。
2. **逻辑玩家焦点与跟随相机分实体。** `LudifexPlayer` 驱动逻辑焦点（沿用现有移动、地形夹取与测试）；`Camera3d` 实体（`FollowCamera`）在 `PostUpdate` 的 transform 传播前放到 `focus - forward * view_distance`。`view_distance = 0` 为第一人称（隐藏主角模型），`4.5` 为默认第三人称；角色根落在其锚点的地表上。
3. **RPG/RTS 控制模式可配置。** `LudifexCamera.control: ControlMode { Rpg, Rts, God }`（默认 `Rpg`；`God` 与 `character_lock` 由 ADR-0013 加入）加 `LudifexConsole.selected_characters: Vec<u32>`：
   - `mode rpg`：选择固定为主角，`viewport_lock` 打开（`mode rpg` 命令；选择命令会提示固定主角）。
   - `mode rts`：默认关 `viewport_lock`，`select character <id>...` 选任意子集（去重、校验存在），`select all` 全选，`select clear` 清空；`inspect` 列出选择。
   两者都是现有控制台命令，Camera 帮助标签也有按钮。
4. **视口锁定与视角锁定是配置项。** `LudifexCamera.viewport_lock`（默认 true）：主角锚点跟随逻辑相机焦点，移动时角色随视口走；false 时角色留在原地，逻辑焦点/相机可独立移动（RTS 自由相机）。`LudifexCamera.view_lock`（默认 false）：`drive_player` 忽略鼠标转视角并把 yaw/pitch 钉在 `locked_yaw`/`locked_pitch`；`camera lock yaw|pitch <度>` 配置锁定角度，`camera distance <d>` 设第一/第三人称。Camera 标签提供 On/Off、角度、距离按钮；控制台命令 `camera viewport_lock`、`camera view_lock`、`camera lock yaw|pitch`、`camera distance` 同样可用。
5. **第三人称相机位置。** 相机实体在 `focus - forward * view_distance`，旋转与逻辑焦点相同，因此鼠标转视角时相机绕主角转，不会让模型瞬移；主角模型只随 yaw 旋转（不随 pitch）。

## 后果

- 选择可用控制台命令，RTS 模式下也可用鼠标点选/框选（ADR-0012）；RPG 固定主角。
- 移动始终驱动逻辑焦点；RPG/视口锁定时主角跟随，RTS/自由视口时角色留在原地，把相机聚焦到选中角色的命令留待后续。
- `sync_character_rig` 用互斥 `Without<...>` 过滤避免 Bevy B0001 查询冲突；`crates/ludifex-app/src/main.rs` 有测试 `rig_locks_camera_to_protagonist_and_switches_to_free_viewport`。控制台测试覆盖 RPG/RTS 选择与锁定命令。
