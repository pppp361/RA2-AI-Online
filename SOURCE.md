# RA2 AI Online · 正式版 1.0 的来源与许可

本项目基于 [VERA 0.4.9](https://github.com/YuriPlanet/vera20k/tree/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2) 开发，独立版本从正式版 1.0 起计。使用其他版本时请自行确认兼容性。上游著作权归 Halvor Nikolai Rusten 和相关贡献者所有。

## 修改说明

修改日期为 2026-12-24。上游代码对应 `YuriPlanet/vera20k` 的 `e7aa8bf0230425835d74643e2c38b6cd5cd0acb2` 修订。

本分支增加了真人主持的本机多实例对局、无头席位、MCP 工具、模型权限、聊天与信标、读图和知识查询，并修改 Windows 桌面入口、用户目录、图标和便携打包流程。本版本移除了上游的内置更新功能及互联网联机功能，保留本机对局和局域网对战。部分内部模块、协议和文件沿用上游标识以保持兼容。此版本为独立项目，上游和 Electronic Arts 均未为此项目提供背书。

## 版本与兼容性

界面及玩家包使用正式版 1.0。Cargo 包和 MCP 服务使用语义化版本号 `1.0.0`。程序以 VERA `0.4.9` 为基准，检查模组 `mod.ini` 中 `[Mod]` 段的 `Needs=` 最低引擎版本要求。局域网联机还会核对构建标识、地图和规则，请各方使用同一版本的完整玩家包。

源码保留了局域网和离线诊断共用的消息类型与旧协议资料。`services/relay-protocol/` 提供数据格式和离线模拟工具，本项目不提供互联网中继服务器。

## 获取对应源码

请从 Windows 玩家包所在的发布条目获取同版本源码。源码版以根目录中的 `Cargo.toml`、`src/`、`integrations/harness/` 和 `packaging/windows/` 为入口。分发 Windows 玩家包时，请在同一下载位置提供同一修订版的完整源码及构建脚本，确保可从同一发布条目获取。上游链接仅标明原始代码来源。

本项目代码按 [GNU GPL 第 3 版](LICENSE-GPL) 及适用的[第 7 节附加条款](LEGAL.md#additional-terms)提供，不附带担保。上游的原始声明保存在 [LEGAL.md](LEGAL.md)。其中列出的上游独立启动器与品牌图像没有用于本修改版。

- This product includes software developed by the [Ares Contributors](LICENSES/Ares.txt).
- This product includes software developed by the [Phobos Developers](docs/en/phobos.md#original-project-and-authors).
- This product includes software developed by the [Kratos Authors](docs/en/kratos.md#original-project-and-authors). See [Kratos PP license](LICENSES/KratosPP.txt).
- 字体及其许可说明见 [src/render/fonts](src/render/fonts/README.md)。
- 玩家版中的 [CPython 3.14.11](https://www.python.org/downloads/release/python-31411/) 和随附模块的许可声明位于 `runtime/python/LICENSE.txt`。源码版仅提供组包脚本。
- Command & Conquer、Red Alert 和 Yuri's Revenge 属于 Electronic Arts。玩家须使用自己拥有的游戏资源。引擎所需冰面地形归档的使用说明见 [Game files](LEGAL.md#game-files)。
