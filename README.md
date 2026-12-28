# FrigginClean

A little Windows toolbox for finding junk, freeing up space and figuring out what your PC is doing.

**Work in progress.** You're welcome to use it now. Read [Use it safely](#use-it-safely) before your first cleanup.

## What can I do with it?

- **Dashboard** shows CPU, memory and system drive usage. Quick scan checks temporary files, startup and devices, then lists available updates from WinGet. Clean and Optimize open the relevant tools for review.

- **Temp Files** finds old temporary files and browser caches. It leaves saved passwords alone.
- **Apps and Startup** show installed apps, games and what launches when you sign in.
- **Storage** shows where your space went and finds duplicate files.
- **Drivers** shows device problems and checks Windows Update for drivers.
- **Tweaks** lets you cut down Windows suggestions, change power settings and pick an IPv4 DNS provider.
- **NetOptimizer** checks your connection, measures ping and shows local HOSTS rules that might explain why a site won't load.

- **Hardware** shows drive health, available temperatures, GPU load and memory modules.
- **DNS Benchmark** in NetOptimizer compares ten public lookups per server. It sends plain DNS queries to your current primary IPv4 servers and three public providers. You choose whether to switch in Tweaks → DNS.

## Get it running

Easiest way is to download newest release from here https://github.com/s3bastianSt/frigginclean/releases. Version v1.2.0 is usable, but sections like "Available application updates".
are still work in progress. Core functionality should be there (no unreasonable measures with no effect just easy+raw cleaning/optimizing) and without adds.

Visit [GitHub Releases](https://github.com/s3bastianSt/frigginclean/releases). When a release is available, download FrigginClean.exe and double-click it on 64-bit Windows with WebView2. No installer is needed. Click the version in the header to check for updates. Preferences and recovery data stay in your Windows profile.

To build it yourself, click **Code → Download ZIP** on GitHub and unpack it, or use Git to clone the repo. Install Node.js LTS, Rust with the MSVC toolchain, Visual Studio Build Tools with **Desktop development with C++**, and WebView2. Open PowerShell in the folder containing package.json and run

~~~powershell
npm ci
npm run tauri dev
~~~

For a standalone build, run `./release.ps1`. You'll find the app in `src-tauri/target/release`.

## Use it safely

Start with a scan. Check the paths before you recycle anything. Old files and identical copies can still matter. Quick duplicate scans only cover part of the selected folder. Close your browser before clearing its cache.

Some uninstallers start right away. Save your work first. Restarting a network adapter drops the connection. Write down custom DNS addresses before switching providers. Automatic uses your network's default. Leave work and VPN settings alone unless you know what they need.

## Thanks

Chris Titus's [Windows Utility](https://github.com/ChrisTitusTech/winutil) helped inspire the idea and shape the plan for FrigginClean.

Enjoy using it? [Buy me a coffee](https://buymeacoffee.com/4rchtect) ☕



