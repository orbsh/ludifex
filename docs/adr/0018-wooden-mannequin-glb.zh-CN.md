# 0018 —— 采用 CC0 绑定 glTF 木质人偶作为角色模型

> **语言：** [英文（主）](0018-wooden-mannequin-glb.md) · 中文

**状态：** Accepted（2026-12-29）。
**日期：** 2026-12-29

## 背景

ADR-0016 用程序化低多边体生成角色。它不符合参考图（`~/Downloads/man.webp`，浅色木质关节人偶）：比例块状、程序化木纹过重、关节只是静态独立网格而不是真正的骨骼。用户要求改用现成资源。

## 决定

1. **使用绑定的 CC0 glTF 资源**：Grab3D「Wooden Mannequin (Rigged)」（`https://grab3d.com/models/characters/stylized-mannequin`，CC0 1.0，免署名），存放在 `assets/wooden-mannequin/stylized-mannequin-rigged.glb`，同目录附来源/许可说明。模型是 1.80 m 浅色白蜡木人偶，胡桃木球关节、小黄铜销、淡木纹，24 关节骨架，带循环 `run`/`walk` 动画。
2. **通过 Bevy glTF 管线加载**：应用特性增加 `bevy_gltf`、`bevy_scene`、`bevy_animation`、`gltf_animation`、`jpeg`、`reflect_auto_register`；`AssetPlugin.file_path` 指向仓库 `assets/` 目录（Bevy 开发模式默认相对可执行文件目录解析）。`MannequinAssets` 加载 `Scene0` 与 `Animation1`（`walk`），启动时建一个共享 `AnimationGraph`；`spawn_mannequin` 把 `WorldAssetRoot` 挂在每个 `CharacterActor` 下并绕 Y 转 π，使人偶面朝角色的 -Z 前方。
3. **骨架由位移驱动**：`start_mannequin_animations` 启动循环 walk 动画并把 glTF 的 `AnimationPlayer` 标记到角色 id；`drive_mannequin_animations` 按根节点每秒位移设置播放速度（静止 0.15 慢步，行走时最高 1.30）。得到真正的关节活动，无需手写关节动画。
4. **删除程序化角色网格**：`lowpoly.rs` 只保留植物；原 `character_*` 生成器及其测试删除。
5. **Gate**：`nu scripts/gate.nu` 全绿（app 10 个测试，含保留的植物测试；world heightmap 7、console 8、plugin 27）。

## 后果

- 角色呈现真正的关节木质画用木偶，木纹很淡；实际画面核对过加载、朝向、落地与骨架动画。
- 应用新增 glTF/JPEG/动画 Bevy 特性与磁盘资产目录依赖；构建略大，二进制需要 `assets/`（开发期路径按仓库编译期路径；后续打包需内嵌或安装资产）。
- 角色外观属于内容：换成别的绑定 glTF 只需替换文件并调整动画索引/旋转常量。
