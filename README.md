<p align="center">
  <img src="assets/logo.png" alt="CheesEnv logo" width="128" height="128">
</p>

<h1 align="center">CheesEnv</h1>

<p align="center">
  Your local development environment in one desktop app — web servers, runtimes, databases, and admin panels, installed and started with a click.
</p>

<p align="center">
  <a href="https://github.com/Kovra-Labs/cheesenv/releases/latest"><img src="https://img.shields.io/github/v/release/Kovra-Labs/cheesenv?label=download" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="Windows, macOS, Linux">
</p>

CheesEnv runs on Windows, macOS, and Linux. It is free and open source under the [MIT License](#license).

## Contents

- [Features](#features)
- [Available modules](#available-modules)
- [Install](#install)
- [Using CheesEnv](#using-cheesenv)
  - [Projects and `.test` domains](#projects-and-test-domains)
  - [Built-in terminal](#built-in-terminal)
  - [Tools in your own terminal](#tools-in-your-own-terminal)
  - [Database panels](#database-panels)
- [Updates](#updates)
- [Your data](#your-data)
- [Privacy](#privacy)
- [Code signing policy](#code-signing-policy)
- [License](#license)

## Features

- **Module Hub**: browse, search, and install web servers, runtimes, databases, and panels. Several versions of the same module can live side by side.
- **Verified downloads**: every module is checked against a signed list before it is installed, and interrupted downloads resume where they stopped.
- **One-click services**: start, stop, or restart one service or all of them, see their status live, and let crashed services restart on their own. Services can start automatically when the app opens.
- **No port fights**: CheesEnv warns when a port is taken and suggests a free one. Every service listens on your own computer only.
- **Projects on `.test` domains**: every folder in your projects folder opens at `<folder>.test`: static sites, PHP (a version per project), or Node.js and Python apps, with optional local HTTPS.
- **Built-in terminal**: tabs with every installed tool (`node`, `php`, `go`, `mysql`, `psql`, `redis-cli`, …) ready to use.
- **Logs**: grouped by module; filter and follow the output of every service.
- **System tray**: closing the window keeps your services running; quit from the tray icon to stop them all. Optionally start CheesEnv in the tray when you log in.
- **Automatic updates** with a list of what changed, shown in your language.
- **English and Indonesian** interface, with light, dark, and system themes and a choice of accent colours.

## Available modules

| Module | Category | Versions | Platforms |
|---|---|---|---|
| nginx | Web server | 1.30 | Windows, macOS, Linux |
| Apache HTTP Server | Web server | 2.4 | Windows, macOS, Linux¹ |
| PHP | Runtime | 8.4, 8.3 | Windows, macOS, Linux |
| Node.js | Runtime | 26 LTS, 24 LTS | Windows, macOS, Linux |
| Python | Runtime | 3.15, 3.14 | Windows, macOS, Linux |
| Go | Runtime | 1.27, 1.26 | Windows, macOS, Linux |
| Composer (with its own PHP CLI) | Tools | 2 | Windows, macOS, Linux |
| Git (portable) | Tools | 2.56 | Windows, macOS, Linux |
| MySQL | Database | 8.4 LTS | Windows, macOS 15+, Linux x64 |
| MariaDB | Database | 12.3 LTS, 11.8 LTS | Windows, Linux x64 |
| PostgreSQL | Database | 18, 17 | Windows, macOS, Linux |
| MongoDB | Database | 9.0, 8.0 (with `mongosh`) | Windows, macOS, Linux (Ubuntu 22.04+ or similar) |
| Redis | Database | 8.10 | Windows, macOS, Linux¹ |
| phpMyAdmin (for MySQL & MariaDB) | Panel | 5.2 | Windows, macOS, Linux |
| pgAdmin 4 (for PostgreSQL) | Panel | 9 | Windows, macOS (Apple Silicon), Linux |

¹ On macOS and Linux, a new Apache or Redis version can appear a little later than on Windows.

**Default ports**: nginx 80, Apache 82, phpMyAdmin 8081, pgAdmin 5050, PHP 9000, MySQL 3306, MariaDB 3307, PostgreSQL 5432, MongoDB 27017, Redis 6379. On macOS and Linux, ports below 1024 move up by 8000 (nginx uses 8080, Apache 8082). Every port can be changed on the Services page.

**Database passwords**: MySQL, MariaDB, and PostgreSQL get a random root password on first start, stored in your system keychain. Find it under **Credentials** on the Services page. MongoDB and Redis run without a password, as they do by default, and are only reachable from your own computer.

On Windows, Apache needs the [Visual C++ Redistributable](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist).

## Install

Download the installer for your system from the [Releases page](https://github.com/Kovra-Labs/cheesenv/releases/latest):

| System | File | How to install |
|---|---|---|
| Windows | `CheesEnv_<version>_x64-setup.exe` (or `.msi`) | Run it |
| macOS | `CheesEnv_<version>_universal.dmg` | Open it and drag CheesEnv into Applications |
| Debian / Ubuntu | `CheesEnv_<version>_amd64.deb` | `sudo apt install ./CheesEnv_<version>_amd64.deb` |
| Fedora / RHEL / openSUSE | `CheesEnv-<version>-1.x86_64.rpm` | `sudo dnf install ./CheesEnv-<version>-1.x86_64.rpm` |
| Any Linux | `CheesEnv_<version>_amd64.AppImage` | `chmod +x CheesEnv_*.AppImage && ./CheesEnv_*.AppImage` |

> The installers are not yet signed with an OS certificate. On **Windows**, SmartScreen may say "Windows protected your PC": click **More info → Run anyway**. On **macOS**, the first launch is blocked: right-click the app and choose **Open**, or run `xattr -cr /Applications/CheesEnv.app`.

## Using CheesEnv

### Projects and `.test` domains

Every folder in `~/CheesEnv/www` is a project that opens at `<folder>.test`. Create one with **Projects → New project**, or simply add a folder there (lowercase letters, digits, and dashes). If the folder has a `public/` subfolder, as in Laravel or Symfony, that becomes the site root.

- **Domains**: click **Register domains** and confirm the administrator prompt once. CheesEnv adds the `.test` names to your hosts file and leaves everything else in it untouched.
- **Project types**: a new project is **Static**, **PHP**, **Node.js**, or **Python** (types whose runtime is installed), and starts with files that run right away. Folders you add yourself are PHP when they hold `.php` files or `composer.json`, otherwise static; change the type on the project card.
- **PHP per project**: pick a PHP version on each project card. CheesEnv starts that version together with the web server.
- **Node.js and Python apps**: give the project the port its app listens on (3000 and 8000 by default) and start the app in the project terminal (`npm run dev`, `python app.py`); `<folder>.test` forwards to it, hot reload included. Pick a runtime version per project, and the project terminal uses it.
- **Code editor**: **Code Editor** on a project card opens the folder in your editor. CheesEnv finds VS Code, Cursor, Windsurf, VSCodium, Zed, Sublime Text, and JetBrains IDEs (PhpStorm, WebStorm, PyCharm, IntelliJ IDEA) by itself; pick one under **Settings → General**, or leave it on automatic.
- **HTTPS**: click **Enable HTTPS** and confirm once. Your projects then also open over `https://`. The certificate only works for `.test` and local addresses, so it cannot be misused for other websites. On Linux, install `libnss3-tools` (or `nss-tools`) so Chrome and Firefox trust it too.
- **Ports on macOS and Linux**: projects open at `http://<folder>.test:8080/`. On Linux, **Use ports 80/443** lets you drop the `:8080`.

### Built-in terminal

**Terminal** opens tabs with your usual shell, in your projects folder or straight in one project (**Terminal** on a project card). Every installed tool is ready to use without any setup. Default shortcuts: copy <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd>, paste <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd>, new tab <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd>, close tab <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>W</kbd>, switch tabs <kbd>Ctrl</kbd>+<kbd>PgUp</kbd>/<kbd>PgDn</kbd>, and clear the screen <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd>. Change any of them under **Settings → Terminal shortcuts**.

### Tools in your own terminal

After installing a module with commands (Node.js, Python, Go, PHP, Composer, Git), CheesEnv asks whether to add it to your global `PATH`. Say yes and `node`, `go`, `php`, `git`, … work in every terminal; you can change this later with **Add to PATH** / **Remove from PATH** in the Module Hub.

- **Already installed elsewhere?** When your computer already has the same command (for example Node.js from your package manager), CheesEnv shows where it is and its version, and you choose: **Use the existing one** (CheesEnv leaves it alone) or **Use CheesEnv's**.
- **Checked for you**: after adding, CheesEnv starts a new shell to see which program really runs, and tells you if another one still comes first.
- **Windows**: CheesEnv's folder goes first in your user `PATH` (no admin rights), ahead of per-user installs and the Microsoft Store `python` alias. Windows always searches the system `PATH` before the user `PATH`, so a program installed for all users (for example `C:\Program Files\nodejs`) still wins there: CheesEnv tells you, and never changes the system `PATH` itself.
- **macOS and Linux**: a marked block is added at the end of your shell start-up files (`~/.zshrc`, `~/.zprofile`, `~/.bashrc`, `~/.profile`, fish's `conf.d`). It puts CheesEnv's folder first without duplicates, also after Homebrew, nvm, pyenv or macOS's `path_helper`. On Linux, apps started from the desktop (editors, IDEs) get it too after your next login (`~/.config/environment.d`).

**Settings → Terminal (PATH)** can do the same, or shows a line to add by hand, for example:

```bash
export PATH="$HOME/CheesEnv/bin:$PATH"          # bash/zsh: add to ~/.bashrc or ~/.zshrc
```

### Database panels

phpMyAdmin (for MySQL and MariaDB) and pgAdmin (for PostgreSQL) are included and kept up to date automatically. While a database is running, its card shows an **Open** button that opens the panel in your browser. Log in with the user and password from **Credentials**. The first pgAdmin download takes a few minutes.

## Updates

CheesEnv checks for a new version when it starts (you can turn this off in **Settings**). Before updating it shows what changed, and after updating it shows "What's new" once. The full history is in **Settings → Changelog**, and in [`CHANGELOG.en.md`](CHANGELOG.en.md) (English) and [`CHANGELOG.md`](CHANGELOG.md) (Indonesian).

## Your data

Everything CheesEnv installs and stores lives in one folder, `~/CheesEnv/`. Your projects are in `~/CheesEnv/www`.

Changes outside that folder are made only after you confirm them: your user `PATH` (when you add a module's commands to it: the user `Path` on Windows; on macOS and Linux a marked block in your shell start-up files and, on Linux, `~/.config/environment.d/60-cheesenv.conf`), the hosts file for `.test` domains, CheesEnv's local certificate authority for HTTPS, and on Windows the Microsoft Visual C++ Redistributable. Remove the `PATH` entry with **Settings → Terminal (PATH) → Remove from PATH** before uninstalling.

## Privacy

CheesEnv has no account, no analytics, and sends no information about you or your projects. It connects to the internet only to:

- check for a new version of the app on GitHub when it starts (turn this off in **Settings**);
- read the signed module list from `kovra-labs.github.io`;
- download the modules you choose to install from their official sources (for example php.net, nodejs.org, GitHub), and on Windows the Visual C++ Redistributable from Microsoft when you agree to install it.

These servers receive the usual details of a download (your IP address and the file requested) under their own privacy policies.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

Windows installers are built from this repository by GitHub Actions ([`release.yml`](.github/workflows/release.yml)) and signed only after an approver confirms the release. Only CheesEnv's own programs are signed; the modules it downloads keep their publishers' signatures and are verified against the signed module list.

Team roles:

- Committers and reviewers: [members of Kovra Labs](https://github.com/orgs/Kovra-Labs/people)
- Approvers: [owners of Kovra Labs](https://github.com/orgs/Kovra-Labs/people?query=role%3Aowner)

Privacy: see [Privacy](#privacy).

## License

CheesEnv is released under the [MIT License](LICENSE). You may use, copy, modify, and share it, including for commercial work, as long as you keep the copyright notice and license text.
