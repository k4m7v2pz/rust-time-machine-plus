# TimeMachine Plus (Rust Port)

苹果 TimeMachine 复刻、超越。支持本地磁盘数据和局域网拉取备份其他电脑，支持多备份硬盘分布式存储。

本项目是 **Rust** 重构版，原 Java 项目位于：
[https://github.com/epcdiy/timemachineplus](https://github.com/epcdiy/timemachineplus)

---

## 用法

```bash
# 1. 复制配置模板并编辑
cp config.toml.example config.toml

# 2. 运行完整备份
cargo run -- backup

# 3. 数据完整性检查
cargo run -- checkdata
cargo run -- checkdatawithhash

# 4. 删除某源根目录的所有备份
cargo run -- delete <root_id>
```

## 许可证

本项目基于 **GNU General Public License v3 (GPLv3)**，继承自原项目许可证。
详见 [LICENSE](./LICENSE) 文件。
