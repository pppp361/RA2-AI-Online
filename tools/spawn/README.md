# 桌面客户端本机与局域网直连工具

这些开发工具用独立的工作目录启动多个客户端，检查 `-SPAWN` 模式下的局域网直连。普通玩家使用[项目启动器](../../README.md)进入游戏，无需安装 Node.js。RA2 AI Online正式版 1.0 基于 VERA 0.4.9 开发，使用其他版本时请自行核对兼容性。

## 生成配置

在项目根目录执行以下命令。用新的临时目录替换 `OUT`，用已有合法游戏资源目录替换 `RETAIL`。本步骤只生成配置，不启动游戏。

```sh
node tools/spawn/spawn-e2e.mjs direct --out OUT --ra2 RETAIL --players 2
```

默认生成 `OUT/p0`、`OUT/p1`。每个目录内包含 `spawn.ini`、地图 `spawnmap.ini`、指向本地资源的 `config.toml` 和窗口配置 `VERA.INI`。请将输出放在源码目录之外，避免提交本地路径和游戏文件。重复使用同一目录会覆盖配置、地图与同名模组。

| 参数 | 含义 |
| --- | --- |
| `--players N`、`--ai N` | 客户端数量默认 2，至少 2。电脑阵营默认 0，双方合计至多 30 个阵营。 |
| `--base-port P` | 每个客户端的 UDP 端口从 P 依次递增，默认从 1300 开始。 |
| `--ips A,B` | 按 `SourceIndex` 顺序填写 IPv4 地址，缺省使用 `127.0.0.1`。仅允许回环、私有和链路本地地址。 |
| `--map FILE`、`--seed N` | 默认地图 `tests/maps/match.map`，随机种子 4242。 |
| `--speed N` | 游戏速度编号为 0 至 6 或 8，默认 2。 |
| `--starts A,B` | 每个客户端的起始位置，`-2` 代表未指定。同一位置可共用阵营。 |
| `--spectators S,T` | 让指定客户端以观察者身份参与本地对局，编号从 0 开始。 |
| `--mod DIR`、`--bots A,B` | 将模组和机器人模块复制到各工作目录。机器人按顺序占用电脑阵营。 |

在各自的 `pN` 目录中运行相同版本的游戏可执行文件，参数为 `-SPAWN -WIN`。局域网多机运行时先按实际地址指定 `--ips`，再将对应目录放至各主机并调整 `config.toml` 的资源路径。参与者应使用相同的地图、规则、模组和版本，并允许相互访问对方的 UDP 端口。

## 在同一台主机运行多个客户端

在具有 POSIX shell 的桌面环境中，设置 `VERA20K_BIN` 为已构建的游戏程序绝对路径。`run.sh` 自动生成配置并以隐藏窗口启动各客户端。

```sh
VERA20K_BIN=/absolute/path/to/vera20k sh tools/spawn/run.sh direct OUT RETAIL 40 300
```

末尾参数分别指定对局内的动作时刻与整场运行的超时秒数。默认在进入对局 40 秒后让 1 号客户端退出，其余客户端延迟 60 秒退出。可以使用 `LEAVER`、`RESIGN`、`BOUND` 调整退出者、投降者和延迟。`KILL` 指定模拟异常退出的客户端编号。`SLOW`、`SLOW_DRAW_MS`、`SLOW_TICK_MS`、`SLOW_PLAN` 可用于模拟某个客户端运行缓慢。

输出位于各客户端目录中的 `stdout.log`、`logs/ra2.log` 和 `spawn_result.json`。排查连接超时可先核对各方地址、端口、配置与启动时刻。排查规则差异时可分别在各工作目录用 `--probe --map spawnmap.ini` 比对 `version`、`rules_digest` 和 `map.source_sha256`。
