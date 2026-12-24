---
layout: default
title: "菜单清单"
lang: zh-CN
---

# 菜单清单

本页按 VERA 0.4.9 的本地菜单整理。RA2 AI Online正式版 1.0 在遭遇战页面提供 1 至 7 号模型席位、群聊、代号和模型权限设置。桌面游戏的网络入口用于局域网对战。互联网菜单与内置更新功能已移除。

**说明**

- 原版标签（`GUI:`、`STT:`、`TXT_` 开头的键）来自玩家游戏目录里的 `ra2md.csf`；本文写的是通行中文译名。VERA 自有标签来自 `src/i18n/vera20k.zh-CN.ini`。
- 【】里是存储位置。没有注明文件的 `[Section] Key` 都存在 VERA.INI 里。
- “仅本次”表示只存在内存中，游戏重启后复位。

## 一、对局外

```
启动
├─ EA 标志 / 片头动画（只能按 Esc 跳过；片头只在首次启动时播放）
├─ 启动画面（至少 6 秒，无操作）
├─ 启动失败卡片（找不到游戏文件 / 菜单加载失败 / config.toml 读取失败 / 设置文件夹不可用）
│   ├─ 退出
│   └─ 导入游戏文件（仅 Android）→ 选择文件夹 / 取消 / 关闭
│
└─ 主菜单
    ├─ 单人游戏
    │   ├─ 新战役 → 战役选择：盟军 / 苏军徽章（点击开始）、难度滑块（简单/普通/困难）【[Options] Difficulty】、返回
    │   ├─ 读取存档（没有存档时变灰）：存档列表（双击读取）、读取、返回
    │   ├─ 遭遇战设置
    │   │   ├─ 玩家名【[MultiPlayer] Handle】
    │   │   ├─ 每行（显示 8 行，最多 120 个位置）：阵营、颜色、起点、队伍；电脑行另有 AI（无/简单/普通/困难，之后是 Bots 文件夹中的每个机器人模块（VERA））
    │   │   │     玩家自己那一行的阵营列表末尾有“观战者”（VERA）：观看两个或更多电脑玩家互相对战
    │   │   ├─ 滑块：游戏速度（含 90 帧/秒与无限制）、资金（5000–10000，另有 30000、100000）、单位数
    │   │   ├─ 勾选框：短局、MCV 可重新打包、出现补给箱、超级武器、可在盟友处建造
    │   │   │     【以上都在 [Skirmish]；各行在 SkirmishSetups.ini】
    │   │   ├─ 快速组队列表：按队伍出生、按队伍配色、平衡队伍、玩家对 AI、AI 分 2/3/4 队、不分队；
    │   │   │     批量席位操作列表：用 AI 填满（简单/普通/困难/随机）、开放已关闭席位、移除所有 AI（VERA）
    │   │   ├─ 地图预览（点击放大）
    │   │   ├─ 开始游戏 / 返回
    │   │   ├─ 游戏选项框：超级武器上限（关、2–20）【[VERA] SuperweaponLimit】、科技等级（1–10）、基地、战争迷雾、
    │   │   │     多工程师、采矿车停战【[Skirmish] TechLevel / Bases / FogOfWar / MultiEngineer / HarvesterTruce】、
    │   │   │     地形变形【[VERA] TerrainDeformation】、允许作弊码【[VERA] SkirmishCheats】、确定
    │   │   └─ 选择地图
    │   │       ├─ 游戏类型列表（含收藏）、地图列表、搜索框、加入/取消收藏【MapFavorites.txt】
    │   │       ├─ 使用地图 / 取消
    │   │       └─ 创建随机地图
    │   │           ├─ 基本：环境、时间、地形（theater）、地图大小（含 VERA 新增的 巨大 到 超巨型，共 4 档）、资源、玩家（2–120）、城区（仅 Ares）
    │   │           ├─ 高级（2 页，13 个 0–100 滑块）：水域、丘陵、建筑、植被、矿区、高原大小、通达性；
    │   │           │     科技建筑、废弃建筑、破坏程度、平民、动物、中立守卫
    │   │           ├─ 附加（3 页）：分享代码、使用代码、上一张地图、我的预设【Maps/VeraPreset1..5.vpr】；
    │   │           │     矿区、城镇、基地空间、出海口、公平油井、中央宝石、道路、氛围、战争痕迹、乡村、地标、城镇栅栏
    │   │           ├─ 按钮：给我惊喜、预览地图、使用地图、保存/读取/删除地图、导出地图（.map）、
    │   │           │     公平起点开/关、预设（1v1 对决 / 30 人混战 / 城市战 / 群岛 / 团队战 / 我的预设）、
    │   │           │     基本/高级/附加 切换、取消
    │   │           └─ 种子浏览器：列表、描述、读取/保存/删除、返回【Maps 文件夹中的 *.SED】
    │   └─ 主菜单
    │
    ├─ 局域网（LAN）
    │   ├─ 大厅：名字、观战勾选框【[MultiPlayer] ObserverMode】、房间列表（双击加入）、玩家列表、聊天、新建、加入、主菜单
    │   ├─ 新建房间框：玩家上限（2–30）、允许观战（均仅本次）、确定/取消
    │   └─ 游戏房间（见下）
    │
    │   游戏房间（局域网）
    │   ├─ 右侧按钮：开始游戏（房主）、游戏选项、选择地图（房主）、返回
    │   ├─ 名单每行：玩家（开放/关闭/AI/踢出/让座/移到观战席）、阵营、颜色、起点、队伍；房主可在队伍间拖动行；上一页/下一页
    │   ├─ 队伍栏（房主）：队伍、房间人数、快速组队列表（按队伍出生、按队伍配色、
    │   │     各快速队伍）、批量席位操作列表（用 AI 填满、全部关闭、开放已关闭席位、移除所有 AI）；
    │   │     每个分组有 加入/观战/排队 按钮，房主另有 添加 AI
    │   ├─ 合作模式难度、聊天；缺地图时：下载 / 离开
    │   └─ 房间游戏选项弹窗，两页：
    │       ├─ 速度、资金、单位数、科技等级、五个原版勾选项、基地、战争迷雾、
    │       │     多工程师、采矿车停战；更多选项
    │       └─ 超级武器上限、可摧毁桥梁、游戏内结盟、禁用尤里、禁用法国、禁用间谍、禁用窃取科技、
    │             地形变形、建筑生产队列；主要选项
    │       【原版项在 [LAN]；VERA 新增项仅本次】
    │
    ├─ 影片与制作人员：抢先看、播放影片 → 影片列表（播放影片/返回）、查看制作人员、主菜单
    │
    ├─ 选项（6 个分页，见下表）
    │   ├─ 键盘：分类、命令列表、快捷键捕获、分配、全部重置【[Hotkey]】
    │   ├─ 模组（网页版没有）：模组列表、使用此模组【config.toml [paths] mod；会重启】、
    │   │   打开模组文件夹、检查文件、新建模组
    │   └─ 主菜单（保存并返回）
    │
    ├─ 退出游戏 → 确认（确定会保存后退出 / 取消）
    │
    └─ 前端 Esc 菜单（VERA 自有；在主菜单、单人游戏、遭遇战、选择地图等页面按 Esc）
        选项、退出游戏（直接退出，不确认）、取消、全屏、性能统计、语言、设置窗口大小（仅桌面版）
```

### 选项窗口（主菜单与对局共用）

| 分页 | 设置项【存储】 |
|---|---|
| **显示** | 缩放【[VERA] Zoom】、显示器【[VERA] Display】、图形 API【[VERA] GraphicsAPI】*(仅 Windows，下次启动生效)*、色觉辅助【[VERA] ColorVisionMode】、队伍颜色强度 1–10【[VERA] HouseColorStrength】*(对局中锁定)*、视觉细节（低/高）【[Options] DetailLevel】、全屏【[VERA] FullScreen】、垂直同步【[VERA] VSync】*(网页版没有)*、战场高刷新率【[VERA] HighRefreshRateInBattle】*(网页版没有)*、原版 4:3 比例【[VERA] OriginalShape】、性能统计 *(不保存)* |
| **游戏** | 难度【[Options] Difficulty】*(对局中锁定)*、Shift 点击批量排队【[VERA] ShiftQueue】、建筑生产队列【[VERA] BuildingProductionQueue】*(下一局生效)*、原版 AI【[VERA] OriginalAI】*(下一场遭遇战；[VERA AI](vera-ai.md))*、自动维修【[VERA] AutoRepair】、Ares（自动/开/关）【[VERA] Ares】*(下次启动生效)*、自定义结局横幅 / 结算画面 / 结局动画【[VERA] CustomEndGameBanner / Score / Movie】、指挥官片段【[VERA] CommanderFeedback】 |
| **界面** | 侧边栏大小（标准/大/特大）【[VERA] Sidebar】、建造列表列数 2–5【[VERA] SidebarColumns】、高清雷达【[VERA] HdRadar】、平滑侧边栏【[VERA] SmoothSidebar】、生命条（原版/所有单位/所有未满血单位）【[VERA] HealthBars】、工具提示【[Options] ToolTips】、目标线【[Options] UnitActionLines】、显示隐藏物体【[Options] ShowHidden】、精简超级武器计时器【[VERA] CompactSuperTimers】、按队伍合并超级武器计时器【[VERA] GroupedSuperTimers】、详细 EVA 文字【[VERA] DetailedEvaText】、便利提示【[VERA] ConvenienceHelp】；按钮：编辑布局 *(仅对局中可用)* |
| **音频** | 音乐音量【[Audio] ScoreVolume】、音效音量【[Audio] SoundVolume】、语音音量【[Audio] VoiceVolume】 |
| **操作** | 滚动速度【[Options] ScrollRate】、右键下令【[VERA] RightClickOrders】、小地图信标【[VERA] MinimapBeacons】、鼠标滚轮缩放【[VERA] MouseWheelZoom】、锁定鼠标到窗口【[VERA] LockCursor】 |
| **常规** | 语言【[VERA] Language】、原版 YR 风格【[VERA] YROriginalStyle】、高清地图预览【[VERA] HdMapPreviews】*(网页版没有)*、跳过片头【[VERA] SkipIntro】*(下次启动生效)*、显示字符串键【[VERA] ShowStringKeys】 |

“战场高刷新率”默认关闭。可在显示页开启，也可在 `VERA.INI` 的 `[VERA]` 节设 `HighRefreshRateInBattle=yes`。无论垂直同步开还是关，只要绘制速度够快，战场就能按显示器刷新率绘制；单位移动更平滑，也会占用更多 GPU 时间。

在 `VERA.INI` 的 `[VERA]` 节中设置 `GroupCreditsDigits=yes`，即可让侧栏资金每三位用半角空格分组（例如 `12 345 678`）。此选项默认关闭。

在 Windows 上，显示页的“图形 API”列表或 `VERA.INI` 中 `[VERA]` 节的 `GraphicsAPI=` 决定下次启动使用的渲染器：`opengl` 以 OpenGL 兼容模式启动，`vulkan` 或 `dx12` 只请求该 API。指定的 API 启动不了时，游戏会弹窗说明，并改用另一个 API 启动，同时跳过此前启动失败过的 API。默认值 `auto` 由游戏自行选择。Vulkan 或 DirectX 12 在启动时卡住或丢失图形设备，下次自动启动会尝试另一个 API，并把失败记录写到 `VERA.INI` 旁的 `GraphicsLostAtStart.txt`。两个 API 都找不到硬件 GPU 时，游戏尝试 OpenGL。环境变量 `WGPU_BACKEND` 优先于上述设置。上面的语言列表会写入 `[VERA] Language=`，也可以手动编辑。

## 二、对局中

```
对局中
├─ 游戏内菜单（Esc 或侧边栏“选项”页签；打开时本地对局暂停）
│   ├─ 游戏控制页（总是先显示）
│   │   游戏速度【[Options] GameSpeed】、滚动速度、三个音量、目标线、显示隐藏物体、工具提示
│   │   按钮：设置窗口大小（仅桌面版）、键盘、声音
│   ├─ 选项列：键盘 + 上面 6 个选项分页（无模组）+ 返回
│   ├─ 声音页：三个音量、随机播放 / 循环播放【[Audio] IsScoreShuffle / IsScoreRepeat】、曲目列表、播放、停止、返回
│   ├─ 键盘页（与前端相同）
│   ├─ 读取 / 保存 / 删除游戏（仅单人）：存档列表、存档名、确认
│   ├─ 中止任务 → 离开 / 重新开始（战役）或 观战（联机）/ 继续任务
│   └─ 继续任务
├─ 外交（侧边栏外交页签或 Tab 键）：每个玩家的 结盟 与 聊天 勾选框；
│     挑衅语音开【[MultiPlayer] LANTaunts】；返回
│   └─ 战役与合作模式里，该页签打开的是任务简报（只有返回）
├─ 重连 / 踢人对话框（有玩家卡住时打开）：建议移除某玩家、退出游戏
├─ 布局编辑（Ctrl+Alt+E 或界面分页的“编辑布局”）：拖动界面部件，保存【veraui.ini】/ 重置；Esc 取消
├─ 命令栏：信标、规划模式、隐藏/显示
├─ 会改动设置的快捷键：
│   Ctrl+Alt+F 性能统计、Alt+Enter 全屏、Ctrl+Alt+L 锁定鼠标、Ctrl+Alt+K 显示字符串键、
│   Ctrl+Alt+H 便利提示、
│   Ctrl+Alt+T 超级武器建筑计时器【[VERA] SuperweaponBuildingTimers；选项里没有对应项】、
│   Alt+A 关系配色
└─ 结算画面
    ├─ 遭遇战 / 联机比分、战役比分：只有继续
    ├─ 合作战役结算：继续 / 退出、聊天
    └─ 战役失败：是否重玩（是 / 否）
```

## 本机模型席位

在电脑难度下拉框选择模型编号。模型在准备阶段可参加群聊并研究房主允许查看的地图。游戏选项控制视野、指令频率、同队协助与资产转交。真人确认所选席位就绪后点击开始。详见[模型对局指南](../../integrations/harness/README.md)。

[VERA 0.4.9 · menu-reference.md](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/zh-CN/menu-reference.md)
