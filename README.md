# PokéLife

Windows 10/11 x64 桌宠。可以领养并命名，让宠物在桌面散步、睡觉和旅行，也可以抚摸、投喂、洗澡和清扫。状态、背包、日记和明信片保存在本地。

## 开始玩

1. 解压 Windows 版，双击 `Play-PokeLife.cmd`。现有伊布素材放在项目的 `private_assets/eevee/`。这套素材未准备时，可以立刻领养项目自带的露芽。
2. 输入宠物名并确认领养。右击宠物打开互动菜单，或从任务栏通知区域的 PokéLife 图标打开状态、设置和退出。
3. 按住左键在宠物身上来回轻扫，用右键菜单的「移动」调整位置。点「喂树果」或「喂口粮」后，宠物会走到树果或食盆旁分口吃完，吃完前可以取消。桌面上的便便可以直接点掉。
4. 从状态窗点「准备行囊」，用一枚树果准备草地小径（30 分钟）或林间浅溪（40 分钟）的旅行。宠物会在状态合适时自行出门。旅行期间可以查看进度、归家倒计时和「旅行手记」。草地可以遇见露芽，溪畔可以找到溪水玻璃石，带回的纪念品可在小屋展示。

个人版伊布素材可以通过现有脚本准备。需要 Python 3 和 Pillow，首次下载固定提交，之后使用本地缓存。来源及署名见项目已有清单。[素材来源](https://github.com/PMDCollab/SpriteCollab/tree/da3105522997824b07237170d98070b537cecede/sprite/0133)

```powershell
python -m pip install Pillow
python tools/prepare_eevee.py
.\Play-PokeLife.cmd
```

## 界面与地区主题

状态窗顶部有六个标签页：状态、小屋、背包、日记、图鉴和设置，切换时窗口位置保持不变。

- 小屋会按宠物当前的状态画出床、食盆、玩具、盆栽和展示柜。所有纪念品都会摆上展示柜，「摆放纪念品」切换重点展示的那件，宠物看到后会写一条回忆日记。
- 背包列出口粮、树果和纪念品的数量与说明，并显示行囊状态。
- 日记把普通记录排成卡片，明信片单独画成信纸。滚动鼠标滚轮可以翻页。
- 图鉴显示收集进度、编号、首次相遇的日期和地点。未发现的物种只显示剪影。
- 日期和时间都按本机时区显示。

界面配色和页眉风景由地区主题决定，内置常磐森林、橘子群岛、月见山之夜和雪峰市四套，在设置里切换。可以在数据目录的 `themes` 下添加自己的主题，用 `pokelife.exe --ui-preview 目录` 预览全部页面。[主题格式](docs/主题.md)

## 备份和资源包

个人资料保存在 `%LOCALAPPDATA%\PokeLife`。如需独立试玩档，可先设置 `POKELIFE_DATA_DIR` 再启动。设置里的「导出备份」会在数据目录写入带时间戳的 JSON。更换或移除程序目录之后，个人资料仍可从数据目录读取。

退出 PokéLife 后可以使用下面的命令导出或导入。导入与正常保存走同一套版本校验和备份流程。

```powershell
.\bin\pokelife.exe --backup .\我的备份.json
.\bin\pokelife.exe --restore .\我的备份.json
```

数据包需放到个人数据目录的 `packs`。重新启动后可在领养界面选择已经通过校验的物种。内置露芽的进化与图鉴流程可直接试玩。[数据包格式](docs/资源包.md)

安装百变怪资源包后，先完成首次领养，再从「状态 → 领养」选百变怪。伊布动画也准备好后，右键百变怪可以「变成伊布」。约 30 秒后恢复原形，也可以在同一菜单手动恢复。[百变怪素材安装与验收](docs/百变怪安装与验收.md)

## 构建和验收

在 Windows 打开项目根目录。若路径含中文且所用链接器处理失败，可把构建目录设在临时目录。

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'pokelife-build'
cargo test --locked
cargo build --release --locked
& (Join-Path $env:CARGO_TARGET_DIR 'release/pokelife-probe.exe') --play
```

原有两帧预研入口仍然可用。运行 `Preview-Eevee.cmd --interact` 可按 90 秒交互模式复核身体点击。直接运行 `pokelife.exe --actions 3` 可以依次查看待机、行走、睡眠、进食和醒来，缩放参数也可用 2 和 4。性能脚本可记录静止、走动、睡眠和隐藏四种场景。[A 线验收记录](research/A线交付与验收.md)

任务边界与 B 线资料见 [AB 双线任务单](AB双线开发任务.md) 和 [A 线交接样例](docs/examples/A线交接.md)。

## B 线联调试玩

在项目根目录打开 PowerShell。安装 Pillow 后，下面的命令准备当前锁定版本的两套素材并创建独立试玩档。已有试玩档可直接设置同一个数据目录并启动。先领养伊布，再从状态页领养百变怪。用真实鼠标右键百变怪即可开始验收。

```powershell
$env:POKELIFE_DATA_DIR = Join-Path $env:LOCALAPPDATA ("Pokelife-review-" + [guid]::NewGuid())
python tools/prepare_eevee.py
python tools/prepare_ditto.py $env:POKELIFE_DATA_DIR
.\Play-PokeLife.cmd
```

逐项结果、素材登记和重开恢复步骤见 [B 线联调与验收](docs/B线联调与验收.md)。
