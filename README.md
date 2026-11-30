# ALTRunNext

[![Latest release](https://img.shields.io/github/v/release/weimeng54/ALTRunNext)](https://github.com/weimeng54/ALTRunNext/releases/latest)
[![Windows build](https://github.com/weimeng54/ALTRunNext/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/weimeng54/ALTRunNext/actions/workflows/windows.yml)
[![MIT License](https://img.shields.io/github/license/weimeng54/ALTRunNext)](LICENSE)
[![Rust](https://img.shields.io/badge/language-Rust-dea584?logo=rust)](src/)

[简体中文](#简体中文) · [English](#english) · [更新日志 / Changelog](CHANGELOG.md)

## 简体中文

ALTRunNext 是一款面向 Windows 11（64 位）的轻量快捷启动器。按 **Alt+R** 呼出，输入快捷项，按 **Enter** 打开程序、文件、文件夹或网址。例如，输入 `cl` 可以找到快捷项为 `calc` 的 Windows 计算器。

### 快速开始

1. 从 [GitHub Releases](https://github.com/weimeng54/ALTRunNext/releases) 下载安装包或便携 ZIP。使用便携版时，解压到有写入权限的文件夹，再运行 `ALTRunNext.exe`。同一发布页的 `release-summary.md` 提供两个包的 SHA-256。
2. 按 **Alt+R** 打开启动面板，使用 **↑ / ↓** 选择结果，按 **Enter** 启动，按 **Esc** 收起面板。
3. 右键单击托盘图标，选择「管理启动项」添加项目，或打开「设置」调整快捷键、语言、主题和呼出声音。设置会在后台自动保存，写入成功后生效。手动输入数值后，按 Enter 或离开输入框即可应用。

Windows 安装包使用 NSIS。首次默认安装到 `C:\Program Files\ALTRunNext`，覆盖安装沿用此前目录。首次安装默认启用登录 Windows 时启动、添加到「发送到」菜单和安装完成后打开。开始菜单和桌面快捷方式均可按需勾选。首次安装会清理当前用户的便携版开机启动和「发送到」入口，并按勾选结果注册安装版。便携版的数据保留在原目录。覆盖升级保留现有快捷方式和系统集成选择。安装向导会列出正在运行的 ALTRunNext 路径。退出列出的程序后，安装会自动继续。静默安装（`/S`）遇到占用时返回退出码 `32`，关闭相关程序后可重试。安装版与便携版都把个人数据保存在程序所在目录内。安装版使用 `<安装目录>\data\<Windows 用户 SID>`，每个账户有自己的文件夹。旧试装版在首次使用时自动从 `%LOCALAPPDATA%\ALTRunNext` 迁移。便携版继续写在 EXE 同级。可通过「备份与恢复」在两种版本之间迁移。在 Windows「已安装的应用」中卸载时，请先退出 ALTRunNext。卸载默认保留个人数据，勾选清除选项可移除当前用户的安装版数据。

### 添加和备份启动项

- 在「设置 → 常规」开启「添加 ALTRunNext 到发送到菜单」。在资源管理器中右键单击目标，选择「显示更多选项 → 发送到 → ALTRunNext」，确认后保存。文件可以使用系统默认应用，也可以为该启动项指定打开程序。在设置里关闭此选项即可移除菜单入口。
- 在管理窗口左侧搜索框按快捷项、名称或路径筛选。「工具 → 检查失效路径」可定位并修复找不到的本地目标。
- 「工具 → 导入启动项」会识别 TSV 或原版 ALTRun 的 `ShortCutList.txt`，可追加或替换。「导入浏览器收藏夹」可从浏览器导出的 HTML 挑选网址。确认后点击「保存」应用。启动项导出为 TSV，设置的导入和导出使用 INI。
- 设置窗口底栏的「备份与恢复」可选择将已保存的启动项、程序设置（含自定义背景和提示音）或使用记录打包为本地 ZIP。恢复启动项默认追加并跳过冲突，也可选择替换当前清单。

### 界面语言

首次启动跟随 Windows 显示语言，也可在「设置 → 常规 → 显示语言」手动切换。英文和简体中文内置，便携包同时附带繁体中文、日语、韩语、法语、德语和西班牙语。将其他 UTF-8 JSON 语言包放在 EXE 同级的 `languages` 文件夹，再重新打开设置即可选用。[语言包格式与翻译说明](languages/README.md)

### 从源码构建

在 Windows 上安装 Rust（MSVC 工具链）、Visual Studio Build Tools 的 C++ 桌面开发组件和 Windows SDK。在仓库根目录运行以下命令，生成的程序位于 `target/x86_64-pc-windows-msvc/release/ALTRunNext.exe`。

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc --bin ALTRunNext
```

图标源文件是 `assets/app.svg`。修改后安装 `resvg-py==0.5.0`，运行 `python tools/build-app-icon.py` 重新生成多尺寸 `assets/app.ico`。可加 `--png app.png` 导出 256 像素 PNG。常规编译直接使用仓库中的 ICO。

作者 [weimeng54](https://github.com/weimeng54) · [联系邮箱](mailto:weimeng54@qq.com) · [反馈问题](https://github.com/weimeng54/ALTRunNext/issues)

项目代码使用 MIT 许可证。第三方资源和依赖的许可随便携包附带。[MIT 许可证](LICENSE)

## English

ALTRunNext is a lightweight launcher for Windows 11 (64-bit). Press **Alt+R**, type an alias, and press **Enter** to open an app, file, folder, or website. Type `cl` to find Windows Calculator, whose alias is `calc`.

### Getting started

1. Get the installer or portable ZIP from [GitHub Releases](https://github.com/weimeng54/ALTRunNext/releases). To use the portable version, extract it to a writable folder and run `ALTRunNext.exe`. The release's `release-summary.md` lists the SHA-256 for both packages.
2. Press **Alt+R** to open the launcher, **↑ / ↓** to select a result, **Enter** to launch it, and **Esc** to hide the panel.
3. Right-click the tray icon to manage launch items or open Settings. Settings include hotkeys, language, theme, and the popup sound. Changes are saved in the background and take effect once written. Press Enter or leave a numeric field to apply a typed value.

The Windows installer uses NSIS. It defaults to `C:\Program Files\ALTRunNext` and remembers the installation directory for upgrades. First-time setup selects launch at Windows sign-in, Send to integration and opening the app after installation by default. Start menu and desktop shortcuts are opt-in. First-time setup removes the current user’s portable sign-in and Send to entries and registers the selected entries for the installed copy. Portable data stays in its original folder. Upgrades keep existing shortcuts and Windows integrations. Setup lists running copies and continues automatically once they exit. Silent setup (`/S`) returns exit code `32` when busy and can be retried after the applications exit. Both distributions keep personal data within their own program directory. The installer keeps a separate profile for each account in `<install directory>\data\<Windows user SID>` and migrates old trial data from `%LOCALAPPDATA%\ALTRunNext` on first use. Portable copies store data beside the executable. Use **Backup and restore** to transfer data between distributions. Exit ALTRunNext before uninstalling from Windows **Installed apps**. Your profile is kept by default. Select the checkbox to remove the current user's installed data.

### Adding and backing up launch items

- In **Settings → General**, enable the Send To integration. In File Explorer, right-click a target and choose **Show more options → Send to → ALTRunNext**, then review and save the launch item. A file can open in the system default app or an app selected for that launch item. Turn off the setting to remove the menu entry.
- Use the search field in the manager to filter by alias, name, or path. **Tools → Check missing paths** lets you locate and repair missing local targets.
- **Tools → Import launch items** detects TSV or the original ALTRun `ShortCutList.txt` and offers to append or replace. **Import browser bookmarks** lets you select URLs from a browser-exported HTML file. Confirm the import and select **Save** to apply it. Exports use TSV for launch items and INI for settings.
- **Backup and restore** in the Settings footer creates a local ZIP with your choice of saved launch items, program settings (including custom backgrounds and sounds), and usage history. Restoring launch items appends and skips conflicts by default, with an option to replace the list.

### Display language

ALTRunNext follows the Windows display language on first launch. You can choose another language under **Settings → General → Display language**. English and Simplified Chinese are built in. The portable package also includes Traditional Chinese, Japanese, Korean, French, German, and Spanish. Add other UTF-8 JSON packs to the `languages` folder next to the executable and reopen Settings. [Language pack format and translation guide](languages/README.md)

### Building from source

On Windows, install Rust with the MSVC toolchain, Visual Studio Build Tools with Desktop development with C++, and the Windows SDK. Run the following command from the repository root. The executable is written to `target/x86_64-pc-windows-msvc/release/ALTRunNext.exe`.

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc --bin ALTRunNext
```

The icon source is `assets/app.svg`. After editing it, install `resvg-py==0.5.0` and run `python tools/build-app-icon.py` to rebuild the multi-size `assets/app.ico`. Pass `--png app.png` to also export a 256 px PNG. Regular builds use the checked-in ICO.

Maintained by [weimeng54](https://github.com/weimeng54) · [Email](mailto:weimeng54@qq.com) · [Report an issue](https://github.com/weimeng54/ALTRunNext/issues)

The project code is licensed under MIT. The portable ZIP includes the notices for third-party resources and dependencies. [MIT License](LICENSE)
