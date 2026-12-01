# GameVault Console Mode

Console Mode runs GameVault's fullscreen Controller View on the Windows gaming PC. Moonlight streams it directly from Sunshine. Use the same Windows account and GameVault installation you use for your local library. Add manual games and configure process matches in ordinary GameVault Desktop.

## Set up Sunshine

1. Install a GameVault Windows build that includes Console Mode. On the gaming PC, launch its executable once with `--console-mode` to check that it opens fullscreen. Close it with Alt+F4 before testing a fresh Sunshine launch.
2. In Sunshine's **Applications** page, add **GameVault Console**. Add the executable under **Detached Commands**, using its actual absolute path.

   ```text
   "C:\Program Files\GameVault\GameVault.exe" --console-mode
   ```

3. Leave **Command**, preparation and undo commands empty. Leave **Run as Administrator** off. If you run Sunshine standalone, start it unelevated. Keep the existing **Desktop** application as a fallback.
4. For the in-game shortcut, use Sunshine's Xbox 360 (`x360`) controller emulation. This is a Sunshine input setting and can also affect other applications. Use a standard-mapped controller on the Moonlight client.

A detached command keeps Sunshine's Windows application job separate from GameVault and the games it starts. Exiting a game returns to the console in the same stream. Disconnecting or choosing **Quit App** in Moonlight can leave GameVault and the current game running on the PC. A new Console stream reconnects to that Windows desktop, where at most one GameVault Console instance runs per Windows session. To close Console Mode itself, use Alt+F4 while GameVault is focused.

[Sunshine application setup](https://github.com/SunshineStream/Sunshine/blob/master/docs/getting_started.md#considerations) · [Sunshine process management](https://github.com/SunshineStream/Sunshine/blob/master/src/process.cpp) · [Sunshine controller configuration](https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2configuration.html#gamepad)

## Connect and play

- On a **Windows client**, install Moonlight PC. On **Android TV, Google TV or SHIELD**, use the Moonlight app in Google Play. On **Apple TV**, install Moonlight from the App Store. Check the Moonlight client list for other platforms. Test community TV ports separately because input and shortcut behavior varies.
- Pair Moonlight with Sunshine on a trusted LAN. For remote use, connect to the gaming PC over the existing private Tailscale route. Add the host by Tailscale IP or MagicDNS name if needed. Android TV and supported Apple TV versions can join Tailscale directly. Use an existing authorized private route for clients without Tailscale. Leave public port forwarding and UPnP off.
- In Moonlight, select **GameVault Console**. Move with the D-pad or left stick. Use A/Cross to select, X/Square to favorite, B/Circle to go back, and the bumpers to switch between Library and Favorites. Press Y/Triangle to open the Console menu while GameVault is focused.

[Moonlight clients](https://moonlight-stream.org/) · [Moonlight pairing and controls](https://github.com/moonlight-stream/moonlight-docs/wiki/Setup-Guide) · [Tailscale for Android](https://tailscale.com/docs/install/android) · [Tailscale for Apple TV](https://tailscale.com/docs/install/appletv)

## Switch games

- During a detected game, hold both stick buttons (L3 and R3) for about 1.5 seconds and release them. The shortcut leaves Guide/Home, Start and Moonlight's standard quit and stats combinations free. The game still receives the stick buttons. If it uses the chord, use its Exit menu or use Moonlight keyboard input and Alt+Tab.
- **Resume Game** brings the detected game window forward. **Close Game** asks the game to close after confirmation. Respond to any save prompt in the game. **Switch Game** requests that same close and returns to the library when the game exits. **Return to Library** keeps the game running and blocks further Play actions until it exits. **Shut Down PC** asks for confirmation before Windows performs a graceful shutdown.
- The console generally returns within about eight seconds of the last matching process exiting. Steam and Epic normally match executables in the install directory. Manual entries normally match the configured executable. If a bootstrapper starts a game elsewhere or a helper stays open, set the exact game executable in **GameVault Desktop → Game options**. Elevated games, exclusive fullscreen games, and games with multiple windows can limit focus or Close Game. Use the game's own Exit menu if GameVault cannot identify a window or Windows rejects the request.
- Console Mode keeps the GameVault window available and uses lightweight process observation for switching. It does not record Console sessions or sample telemetry. The normal Desktop launch modes and Phase 4 Cloud dashboard **Play** still work as before.

[Moonlight controller shortcuts](https://github.com/moonlight-stream/moonlight-qt/blob/master/app/streaming/input/gamepad.cpp) · [Steam Guide button chords](https://partner.steamgames.com/doc/features/steam_controller/getting_started_for_players) · [Windows foreground rules](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow)

## Windows session readiness

| Host state | What to expect |
| --- | --- |
| Signed in and unlocked | Start **GameVault Console** directly. |
| Locked | The signed-in session and its games remain. Try **Desktop** and manually unlock with your existing Windows PIN or password using a keyboard connected to the client. This works only if your Sunshine installation, capture/display setup and Windows policy permit lock-screen input. |
| Signed out | GameVault needs the gaming user's interactive session. Try **Desktop** if the Sunshine service can capture the sign-in screen. Sign in manually, then start **GameVault Console**. |
| Sleeping | Wake the PC first. Use the existing Cloud Wake-on-LAN path if it works with your hardware and network. A previously signed-in session may wake locked. |
| Cold boot or full shutdown | Wake-on-LAN support depends on firmware, network adapter and Windows power state. Sunshine and the private route must be available before remote sign-in is possible. You need physical access for preboot prompts such as a BitLocker PIN. |

Tailscale's Windows **Run unattended** option can keep the private route up before user sign-in. It leaves Windows authentication in place. Keep physical access available until you've tested **Desktop** unlock and sign-in on your own host. Controller-only Windows sign-in is outside Console Mode.

[Sunshine Windows service](https://github.com/SunshineStream/Sunshine/blob/master/tools/sunshinesvc.cpp) · [Tailscale unattended mode](https://tailscale.com/docs/how-to/run-unattended) · [Windows power states](https://learn.microsoft.com/en-us/windows/win32/power/system-power-states) · [BitLocker](https://learn.microsoft.com/en-us/windows/security/operating-system-security/data-protection/bitlocker/)

## Physical verification

On Windows Moonlight and your intended TV client, check the following with a physical controller.

1. Connect and reconnect a controller. Move through the Library, Favorites, game details and confirmation dialog using the controller alone. Check text size and focus at the TV's streaming resolution.
2. Launch one Steam, one Epic and one manual game. Exit each from inside the game and verify that the same Moonlight stream returns to fullscreen GameVault with focus on the game or its Play button.
3. Hold and release both stick buttons during a game. Test **Resume Game**, cancel a close, then confirm **Switch Game** and launch a second title in the same stream. Test any game-specific button overlap, exclusive fullscreen and save prompts.
4. Disconnect and resume while a game runs. Check that the **Desktop** entry still works. Verify lock, sign-out and sleep separately with a client keyboard and physical access to the host. Test **Shut Down PC** only after saving work and confirming you can wake or power on the PC again.
