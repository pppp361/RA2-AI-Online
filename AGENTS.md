# 安装 RA2 AI Online

本文件面向收到明确安装请求的本地 Agent。代码审阅和普通问答无需运行安装脚本。

- 用户提供仓库地址并要求安装时，在 Windows x64 主机上使用该仓库根目录的 [Install.ps1](Install.ps1)，按 [README](README.md#让-agent-安装游戏并配置-mcp) 选择当前客户端。无需用户手工填写 Python 路径或复制配置。
- 在 PowerShell 中执行 `powershell.exe -NoProfile -File .\Install.ps1 -Client Codex`，Claude Code 使用 `-Client ClaudeCode`，DeepSeek Harness 使用 `-Client DeepSeek`。从源码 ZIP 运行时附上 `-Repository` 和用户提供的 GitHub 仓库根地址。本地完整玩家包可用 `-PlayerDir`，离线时可用 `-PlayerZip` 与同目录的校验清单。
- 其他客户端按 [通用接入](README.md#其他-agent-的通用接入)办理。先核实它能在本机启动 stdio 服务、实际读取的配置位置和作用范围。对顶层为 `mcpServers` 或 `servers` 的标准 JSON，使用 `-Client Generic -ConfigPath <文件路径>`，新建 `servers` 列表时加 `-ConfigKey servers`。其他格式先用 `-Client Generic` 导出，再通过客户端支持的 CLI 或配置方式注册。不要猜测路径或将导出结果覆盖到已有文件上。
- 只写入用户请求的客户端，保留已有服务和密钥。再加 `-CheckOnly` 核对配置与实际 MCP 握手。不带配置路径的通用模式只检查服务。重新加载或通过客户端自己的工具列表确认注册，区分“已导出”和“已连接”。报告游戏路径、检查结果和需要的会话刷新步骤。仅安装时不调用 `join_match`。玩家自行选择拥有的零售资源，模型由客户端提供。
