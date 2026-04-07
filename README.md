# NeoDB 观影记录同步工具

这是一个用 Rust 编写的脚本，用于将 NeoDB 的「已看」电影同步到本地 TOML 格式的数据库中。

## 快速开始

1. **配置环境变量**：
   复制 `.env.example` 为 `.env`，并填入你的 `NEODB_TOKEN`。

2. **运行同步**：

    ```bash
    # 使用默认配置运行
    cargo run

    # 查看帮助信息（查看参数用法）
    cargo run -- --help

    # 手动指定文件路径同步
    cargo run -- --path my_list.toml
    ```
