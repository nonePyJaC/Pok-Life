# PokéLife 开工包

个人 Windows 桌宠的需求拆分、任务表与技术预研工程。先看《PokeLife\_需求拆分与开工方案.md》，按《开发任务清单.csv》里的依赖取任务。首版只有一只伊布，短途旅行排在基础养成之后。

## 现在能看到什么

当前程序显示 3 倍像素大小的伊布，两帧待机约 10 秒后自动退出。本地工程目录已备好个人素材与 Release 程序，可双击 `Preview-Eevee.cmd`。码包中的脚本和清单足以重建该预览。压缩包提供本次构建的程序和源码；新电脑需先准备个人素材，详见下文。

## 素材准备

在本目录打开 PowerShell。Python 3 与 Pillow 用于生成本地预览帧。脚本首次访问固定提交的 SpriteCollab 文件，重跑会复用已取得的数据。游戏原型运行时完全离线。。

```powershell
python -m pip install Pillow
python tools/prepare_eevee.py
.\Preview-Eevee.cmd
```

本机已生成的 `private_assets/` 保存原始 XML、6 张动作图及对应偏移图、原始说明和署名。压缩包不含第三方角色图，使用脚本可恢复同一版本。逐动作清单在 `research/eevee-inventory.json`。这批动作的署名为 CHUNSOFT，来源记录的授权字段为 Unspecified。[上游来源](https://github.com/PMDCollab/SpriteCollab/tree/da3105522997824b07237170d98070b537cecede/sprite/0133)

## 重新构建和采样

Windows x64、Rust stable 与 Cargo，本次验证为 GNU 工具链。以下构建目录设置可避免部分 GNU 链接器处理中文目标路径时失败。有本地缓存时可在 Cargo 命令中追加 `--offline`。

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'pokelife-build'
cargo test --locked
cargo build --release --locked
$probe = Join-Path $env:CARGO_TARGET_DIR 'release/pokelife-probe.exe'
& $probe --preview
.\tools\measure.ps1 -Exe $probe
```

`--preview` 在当前桌面预览，`--static` 在独立测试桌面仅提交一帧，`--isolated` 在独立测试桌面轮播。三种模式都约 10 秒退出。采样脚本按静止、换帧的顺序运行，并覆盖本工程内的 `research/benchmark.json`。文件中的首次数据及测试口径也已写入开工方案。当前工程仅覆盖渲染链路，未连接菜单、照顾、移动和存档。

## 第一张开发任务卡

**任务 T01。** 在现有图像加载和分层窗口的基础上实现宠物身体点击反馈，并保持正在使用的其他应用可以正常输入。保留真实 Alpha 透明；用实际下层浏览器按钮验证透明区命中。再测试双屏的负坐标、高 DPI，以及显示后正在编辑的文本框焦点。提供操作步骤、实测结果和仍失败的组合。此卡完成后接 T04/T05，不提前接入旅行。

**当前已知问题。** 焦点、跨进程鼠标穿透、全屏隐藏、双屏和长驻性能仍待真机验收。参考项目 Nekodachi 的源码已查阅，本机依赖源无法获取其 winresource 构建依赖，无对照程序的本机性能数据。本项目原型的 Release 构建与短测独立通过。

## 文件

| 文件                                                   | 用途                                           |
| ------------------------------------------------------ | ---------------------------------------------- |
| 开工方案和任务 CSV                                     | 版本边界、需求、接口、验收、排期和偏好草案     |
| src/main.rs、Cargo.toml、Cargo.lock                    | 独立的 Win32 渲染探针和 3 个帧格式测试         |
| tools/prepare_eevee.py                                 | 获取已锁定版本的素材，核对数据，生成待机预览帧 |
| tools/measure.ps1                                      | 顺序采集两个运行场景的资源指标                 |
| research/eevee-inventory.json、research/benchmark.json | 素材清单和本次采样原始记录                     |
| bin/pokelife-probe.exe、Preview-Eevee.cmd              | 已编译的 x64 预览程序和启动入口                |
