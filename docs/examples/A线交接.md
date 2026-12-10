# 给 B 的接入样例

状态窗口接收已结算的宠物状态。先用这个例子写展示，再用游戏内的喂食结果复核。

```json
{"name":"露露","action":"待机","satiety":97,"energy":72,"cleanliness":76,"mood":74,"response":"已经吃饱了。"}
```

数值通常在 0–100。B03 可把下面保存为独立的 `clamp_stat.rs`，再运行 `rustc --test clamp_stat.rs`。测试程序在 Windows 下是 `clamp_stat.exe`，在 macOS 下是 `clamp_stat`。

```rust
fn clamp_stat(value: i32) -> u8 {
    if value < 0 { 0 } else { value as u8 }
}

#[test]
fn values_stay_in_range() {
    assert_eq!(clamp_stat(-1), 0);
    assert_eq!(clamp_stat(50), 50);
    assert_eq!(clamp_stat(101), 100);
}
```

第一轮学习任务是改 `clamp_stat` 直到三个检查都通过。

道具、物种和日记模板的有效记录见 [content.json](../../data/content.json)。日记用 `{name}` 和 `{place}` 插值。领养、抚摸、喂食、洗澡、旅行归来和进化有各自的模板名。旅行明信片按预先保存的天气选择模板。同一次归来结算生成的日记和奖励会一起保存。

B03 已接入正式属性计算。上面的代码保留为练习题；完成版见 [game.rs](../../src/game.rs)，可运行 `cargo test --locked player_content_uses_event_time_and_the_selected_pet` 验证。
