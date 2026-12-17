# Changelog

English edition of [`CHANGELOG.md`](CHANGELOG.md), which explains the format.
Keep both files in step: same versions, same entries.

## [Unreleased]

## [0.7.2] - 2026-12-17

### Changed

- CheesEnv has moved to `github.com/pipsyrs/cheesenv`. Update to this version
  so the latest module list keeps loading.
- The installer and the app now name pipsyrs as the publisher.

## [0.7.1] - 2026-12-13

### Changed

- The module list's signing key has changed. Update to this version so new
  modules (including Go) and module updates show up in the Module Hub.
- When the latest module list can't be loaded, the Module Hub keeps showing the
  saved one instead of an error.

## [0.7.0] - 2026-12-13

### Added

- Go runtime (1.27 and 1.26) in the Module Hub, with `go` and `gofmt`
  commands that can be added to PATH.
- When adding commands to PATH and the computer already has another copy
  (for example Node.js from the system), you choose whether to use the
  existing one or CheesEnv's; its location and version are shown.
- After adding to PATH, CheesEnv checks which program a new terminal really
  runs, and tells you when another one still comes first.

### Changed

- The Module Hub shows every module's versions right away, without the
  "Choose version" button.
- The Module Hub filters are just "All" and "Installed".
- CheesEnv's commands now always come first on PATH: also in zsh login
  shells, sh/dash, and Linux desktop apps, without duplicate entries in nested
  shells.

### Fixed

- `git` on macOS and Linux can now clone, fetch, and push over HTTPS.
- Python's `pip` on Windows can now be added to PATH and used (existing
  installs are fixed too).

### Security

- Shell start-up files that are symlinks (dotfiles) or private (for example
  mode 600) stay that way when PATH is changed.

## [0.6.1] - 2026-12-07

### Fixed

- `php artisan serve` no longer fails with "Failed to listen" in any Windows
  terminal (newly installed PHP).

## [0.6.0] - 2026-12-07

### Added

- Projects no longer have to be PHP: when creating one, pick its type
  (Static, PHP, Node.js, or Python) from the installed modules, with starter
  files that run right away.
- Node.js and Python projects open at `<name>.test` through their app's port
  (hot reload included), and each project can choose its runtime version;
  the project terminal uses that version.

### Changed

- A project's type, runtime version, and port can be changed right on its
  card. Existing projects keep working as before.

## [0.5.0] - 2026-12-06

### Removed

- The Docker CLI and Docker Compose modules are removed from the Module Hub.
  Versions already installed are removed automatically when the app opens,
  together with their commands on PATH and CheesEnv's entries in Docker's
  configuration (`~/.docker/config.json`). Docker Desktop and other Docker
  installs are not touched.

## [0.4.3] - 2026-12-06

### Fixed

- Windows: commands added to PATH (git, node, php, python, docker, …) now
  work from every program, not only a terminal. Before, npm (`npm version`),
  some VS Code extensions and other tools failed with `spawn EINVAL`.
  Existing commands are updated automatically when the app opens.

## [0.4.2] - 2026-12-06

### Added

- Docker Compose module: `docker compose` and `docker-compose` work from any
  terminal. CheesEnv registers it in Docker's configuration
  (`~/.docker/config.json`) and removes it again when the module is
  uninstalled.

### Changed

- The Docker module's description now says it is only the CLI and needs a
  Docker Engine (Docker Desktop, WSL2 or a remote engine).

## [0.4.1] - 2026-12-06

### Changed

- Git and Docker now show their official logos in the Module Hub.

### Fixed

- pgAdmin no longer downloads again every time the app opens; the missing
  Windows-only dependencies are now included.
- On Windows with long path support turned off, CheesEnv now offers to turn
  it on (administrator permission needed) and then installs pgAdmin, instead
  of failing silently.

## [0.4.0] - 2026-12-06

### Added

- Git (portable) and Docker CLI modules in the Module Hub.
- After installing a module with commands (PHP, Node.js, Git, Docker, …),
  CheesEnv offers to add it to the global PATH so it works in any terminal;
  also available in Settings → Terminal (PATH).
- On Windows, modules that need the Microsoft Visual C++ Redistributable
  (PHP, Apache, MySQL) offer to install it when it is missing.
- A Downloads list in the sidebar shows everything being downloaded and
  installed, with its progress, from any page.

### Changed

- The installer and the app now name Kovra Labs as the publisher.

### Fixed

- The `php` command is now available outside the built-in terminal, with
  common extensions (openssl, mbstring, curl, …) enabled on Windows.

## [0.3.0] - 2026-12-02

### Added

- Code Editor button on every project card that opens the project folder in
  VS Code, Cursor, Zed, Sublime Text, PhpStorm, or another installed editor;
  choose the editor in Settings → General.
- Configurable terminal shortcuts (copy, paste, new tab, close tab, switch
  tabs, clear screen) in Settings → Terminal shortcuts.

### Changed

- The layout adapts to small windows: the sidebar shrinks to icons, and the
  project card buttons, the Logs toolbar, and Settings rows no longer overlap
  or get cut off.
- The log list is grouped by module, with clear names such as Service output,
  Errors, and Access.

## [0.2.0] - 2026-11-27

### Added

- Accent colour choice (Cheese, Blue, Teal, Violet) in Settings → General.
- "Run when the computer starts" option: CheesEnv opens in the tray at login.
- Composer module in the Module Hub, with its own PHP CLI; the `composer`
  command is available in the terminal.

## [0.1.0] - 2026-11-27

### Added

- First CheesEnv release: manage local web servers, runtimes and databases on
  Windows, macOS and Linux.
- Module Hub: nginx, Apache, PHP, Node.js, Python, MySQL, MariaDB,
  PostgreSQL, MongoDB and Redis, plus phpMyAdmin and pgAdmin installed
  automatically with their database.
- Projects: every folder in `~/CheesEnv/www` opens right away at
  `folder-name.test`, with a PHP version per project.
- Local HTTPS for `.test` domains without browser warnings.
- Linux: projects open without `:8080` (ports 80 and 443).
- Built-in terminal with tabs; the default Node.js and Python versions also
  work from any terminal.
- System tray icon; closing the window keeps services running.
- Automatic updates with a changelog: see what an update brings before
  installing it, a "What's new" summary after updating, and the full history
  in Settings.
