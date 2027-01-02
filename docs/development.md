# FloatKey 开发与测试

[返回首页](../README.md) · [使用指南](guide.md)

## 构建和测试

使用 Rust stable、x64 MSVC 工具链及 Visual Studio C++ Build Tools。静态链接 CRT。主界面使用 GPUI 的 Direct3D 11 渲染器和 DirectWrite。编辑器通过 wry 使用 WebView2。

```powershell
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target/release/floatkey.exe dist/FloatKey.exe
```

## 渲染流程

- 单个无激活置顶窗口负责输入、触摸、拖动、快捷键、会话通知和布局热加载。窗口使用 `WS_EX_NOREDIRECTIONBITMAP`，通过窗口区域实现按键间隙穿透。Win32 消息循环按需触发重绘，低带宽模式仍可减少按键反馈。
- `ui::items` 和 `ui::paint::Frame` 使用物理像素坐标。键盘、悬浮球和设置页共用 GPUI Scene、Quad 和 MonochromeSprite，由 Direct3D 11 通过 DirectComposition 提交。
- `ui::text` 用 DirectWrite 完成字体选择、排版、窄键缩字和省略号处理。缓存未命中时，Direct2D 将文字绘制到 WIC 位图，GPUI 将透明度蒙版缓存到纹理图集。按键状态变化时可以复用蒙版。
- 旧配置的 `renderer` 字段会被忽略，下次保存时移除。远程会话使用相同的渲染器。启动时无法创建图形设备会显示错误。运行中绘制失败后释放设备并重试一次，仍失败则保存配置并报告错误。

## 窗口与 GPU 测试

桌面测试使用隔离实例及临时配置。

```powershell
cargo test --release --locked --test desktop -- window --ignored --test-threads=1
cargo test --release --locked --test desktop -- input --ignored --test-threads=1
```

第一项验证不激活样式、收展、长按打开设置、热加载和模拟会话断开及恢复。第二项需要已解锁且处于连接状态的交互桌面，向临时 EDIT 控件发送 F6、方向键、中文、emoji 及左右 Ctrl、Alt、Shift。测试期间请勿切换窗口。无法取得前台焦点时测试会在投递按键前失败。

以下测试需 Direct3D 11。它从隐藏窗口直接读回渲染结果，检查圆角、按下和释放、间隙像素及窗口区域，并检查会话恢复后能否复用同一窗口。可省略 `FLOATKEY_TEST_FRAMES` 以跳过保存 PNG。

```powershell
New-Item -ItemType Directory -Force target/gpu-frames | Out-Null
$env:FLOATKEY_TEST = "1"
$env:FLOATKEY_TEST_FRAMES = "$PWD/target/gpu-frames"
try {
    cargo test --release --locked --features gpu-test --bin floatkey gpu_frames -- --ignored --nocapture
} finally {
    Remove-Item Env:FLOATKEY_TEST, Env:FLOATKEY_TEST_FRAMES
}
```

可选的编辑器端到端测试使用 Node.js 和 Playwright，仅测试时使用隔离的 WebView2 调试实例。先在项目根目录构建发布版，再运行以下命令。

```powershell
npm install --prefix target/qa playwright-core --no-audit --no-fund
node tests/editor.cjs
```

## v0.4.2 按住说话

- 已有的普通键 `RCtrl` 和 `LCtrl` 绑定无需重建。按住时按钮持续高亮，低带宽模式也会显示。高亮仅表示 FloatKey 已发出按下事件。
- 在悬浮键盘上测试，编辑器预览不会发送按键。若实体右 Ctrl 有效而悬浮键无效，请确认语音软件运行在同一个 Windows 会话中，并支持模拟键盘输入。
- 自动测试覆盖按下、持续保持、释放、滑出、失去捕获、断线、退出及组合键。实际录音和转写还需要在对应的语音软件中验证。

## v0.4.1 验收记录与限制

- Windows x64 单文件 EXE 约 1.11 MiB。19 项单元测试覆盖按键映射、扫描码和扩展位、修饰键锁定、布局解析等。窗口测试及编辑器搜索、录制、保存回归通过。当前会话的临时输入框未取得前台焦点，真实按键投递回归未完成。
- 在隔离目录实测新建、复制、跨行拖拽、录制、撤销与重做、预览、保存启用、冲突保护、JSON 导入及系统另存为导出。检查了 390 像素宽的窄屏排版。手机直接触摸、多显示器切换及真实 RDP 重连未做端到端实机验证。
- 不同程序对 Unicode 模拟输入的支持有差异。普通权限进程可能无法向管理员窗口发送按键，程序不会自动提权。
