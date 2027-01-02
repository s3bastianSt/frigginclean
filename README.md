# FrigginClean

<p align="center">
  <img src="public/network.gif" width="720" alt="A pixel-art samurai meditating under a waterfall">
</p>

**Find out what's taking up space, slowing down startup or making your connection feel sluggish.** FrigginClean gives you the details and lets you decide what to change.

No magic speed boosts, RAM cleaners or blanket registry fixes. If your network settings already look good, FrigginClean leaves them alone.

[Download FrigginClean.exe from GitHub Releases](https://github.com/s3bastianSt/frigginclean/releases/latest)

On Android? Check out my other app, [FrigginClean Mobile](https://github.com/s3bastianSt/frigginclean_mobile).

![Dashboard showing CPU, memory, disk usage and quick actions](screenshots/dashboard.png)

![NetOptimizer with ping checks and DNS benchmarking](screenshots/netoptimizer.png)

*Screenshots use sample data.*

FrigginClean is a **work in progress** and ready to try. Start with a Quick scan and read [Use it safely](#use-it-safely) before making changes.

## What you can do

- **Free up space** by reviewing temporary files, browser caches and duplicate files. FrigginClean checks full file hashes before showing duplicates.
- **Manage apps and startup** by finding installed programs and games, launching uninstallers and choosing which supported apps start with Windows.
- **Check your hardware** for device problems, driver updates, disk health and available temperatures. Use the shortcuts in **Hardware** to jump to CPU cores, threads, cache and instruction support, plus your mainboard, BIOS and a side-by-side comparison of RAM modules. Health highlights differences and shows the L1, L2 and L3 cache sizes when available.
- **Explore a drive** by opening **Partitions** in Hardware. See the file system, a space usage bar and free space, then select **Analyze storage** to scan that volume. For NTFS, **Check file system** opens a Windows online check with administrator approval. Expand **Details** to copy the GPT type. Hidden partitions and unallocated space are shown separately.
- **Test your connection** with pings and a DNS benchmark. Compare response times before choosing a DNS provider.
- **Adjust Windows** by turning off suggestions, changing power plans and restoring saved tweaks.

**Application updates** is still a work in progress. The dashboard lists updates found by WinGet for you to review.

## Get it running

Download FrigginClean.exe under **Assets** and double-click it. The portable app runs on 64-bit Windows with WebView2. Click the version in the header to check for new releases. [GitHub Releases](https://github.com/s3bastianSt/frigginclean/releases)

## Build from source

Install Node.js LTS, Rust with the MSVC toolchain, Visual Studio Build Tools with **Desktop development with C++**, and WebView2. Clone the repo or download the ZIP under **Code** and unpack it. Open PowerShell in the project folder and run

~~~powershell
npm ci
npm run tauri dev
~~~

For a portable build, run ./release.ps1. Find the executable in src-tauri/target/release.

## Use it safely

Check the full paths before recycling files. Two identical copies can serve different purposes. Close browsers before clearing caches and save your work before uninstalling apps.

If Windows denies access to drive counters, **Retry as administrator** repeats the read-only check. Some drives and controllers may still leave readings unavailable.

Windows handles scheduled drive maintenance. Hardware shows the task status and explains when extra optimization runs can add unnecessary disk activity.

Restarting a network adapter interrupts your connection. Save your current DNS addresses before switching, especially if you use a VPN.

## Thanks

Chris Titus's Windows Utility inspired the idea and helped shape the plan for FrigginClean. [Windows Utility](https://github.com/ChrisTitusTech/winutil)

Enjoying FrigginClean? [Buy me a coffee](https://buymeacoffee.com/4rchtect)

## Licenses

Click the Windows version label in the header and choose **Open source licenses** to read the notices offline. See [the project license](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.txt) for license texts and MPL source downloads. The build regenerates the notices from installed packages.

To refresh both example screenshots after a build, install Chrome, run `npm install --prefix .ui-test playwright-core@1.66.1` and run `node readme-shots.cjs`. The script uses sample data.
