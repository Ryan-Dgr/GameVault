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

A detached command keeps Sunshine's Windows application job separate from GameVault and the games it starts. Exiting a game returns to the console in the same stream. Disconnecting or choosing **Quit App** in Moonlight can leave GameVault and the current game running on the PC. A new Console stream reconnects to that Windows desktop, where at most one GameVault Console instance runs per Windows session. To close the launcher, choose **Exit GameVault** in the Console menu.

[Sunshine application setup](https://github.com/SunshineStream/Sunshine/blob/master/docs/getting_started.md#considerations) · [Sunshine process management](https://github.com/SunshineStream/Sunshine/blob/master/src/process.cpp) · [Sunshine controller configuration](https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2configuration.html#gamepad)

## Connect and play

- On a **Windows client**, install Moonlight PC. On **Android TV, Google TV or SHIELD**, use the Moonlight app in Google Play. On **Apple TV**, install Moonlight from the App Store. Check the Moonlight client list for other platforms. Test community TV ports separately because input and shortcut behavior varies.
- Pair Moonlight with Sunshine on a trusted LAN. For remote use, connect to the gaming PC over the existing private Tailscale route. Add the host by Tailscale IP or MagicDNS name if needed. Android TV and supported Apple TV versions can join Tailscale directly. Use an existing authorized private route for clients without Tailscale. Leave public port forwarding and UPnP off.
- In Moonlight, select **GameVault Console**. Move with the D-pad or left stick. Use the right stick to scroll lists, game details and dialogs while keeping your selection. Use A/Cross to select, X/Square to favorite and the bumpers to switch between Library and Favorites. Press Y/Triangle or Back/View to open the Console menu. B/Circle goes back and opens the menu from the Library.

[Moonlight clients](https://moonlight-stream.org/) · [Moonlight pairing and controls](https://github.com/moonlight-stream/moonlight-docs/wiki/Setup-Guide) · [Tailscale for Android](https://tailscale.com/docs/install/android) · [Tailscale for Apple TV](https://tailscale.com/docs/install/appletv)

## Switch games

- During a detected game, hold both stick buttons (L3 and R3) for about 1.5 seconds and release them. The shortcut leaves Guide/Home, Start and Moonlight's standard quit and stats combinations free. The game still receives the stick buttons. If it uses the chord, use its Exit menu or use Moonlight keyboard input and Alt+Tab.
- **Resume Game** brings the detected game window forward. **Close Game** asks the game to close after confirmation. Respond to any save prompt in the game. **Switch Game** requests that same close and returns to the library when the game exits. **Return to Library** keeps the game running and blocks further Play actions until it exits. **Shut Down PC** asks for confirmation before Windows performs a graceful shutdown.
- **Exit GameVault** saves pending launcher settings and closes the launcher. If a game is starting or running, confirm that it may keep running. Both this prompt and **Shut Down PC** start with **Cancel** focused.
- The console generally returns within about eight seconds of the last matching process exiting. Steam and Epic normally match executables in the install directory. Manual entries normally match the configured executable. If a bootstrapper starts a game elsewhere or a helper stays open, set the exact game executable in **GameVault Desktop → Game options**. Elevated games, exclusive fullscreen games, and games with multiple windows can limit focus or Close Game. Use the game's own Exit menu if GameVault cannot identify a window or Windows rejects the request.
- Console Mode keeps the GameVault window available and uses lightweight process observation for switching. It does not record Console sessions or sample telemetry. The normal Desktop launch modes and Phase 4 Cloud dashboard **Play** still work as before.

[Moonlight controller shortcuts](https://github.com/moonlight-stream/moonlight-qt/blob/master/app/streaming/input/gamepad.cpp) · [Steam Guide button chords](https://partner.steamgames.com/doc/features/steam_controller/getting_started_for_players) · [Windows foreground rules](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow)

## Windows session readiness

| Host state | What to expect |
| --- | --- |
| Signed in and unlocked | Start **GameVault Console** directly. |
| Locked | Windows is awake and your signed-in session and games remain. Open **Desktop** and unlock with your Windows PIN or password using the client's keyboard if Sunshine can display and interact with the lock screen. |
| Signed out | Open **Desktop** if Sunshine can display and interact with the sign-in screen. Sign in as the gaming user before starting **GameVault Console**. |
| Sleeping | Wake the PC first, using the existing Cloud Wake-on-LAN path if supported. Sleep preserves your session, which can wake locked. |
| Cold boot or full shutdown | Start the PC. Wake-on-LAN depends on firmware, the network adapter and the power state. Windows starts a fresh user session at sign-in. Preboot prompts such as a BitLocker PIN require physical access. |

1. Install Sunshine as a Windows service using its Windows installer, keep its **Desktop** entry and pair Moonlight while you have physical access to the host. Sign in as the Windows user who owns the GameVault library. [Sunshine Windows service](https://docs.lizardbyte.dev/projects/sunshine/latest/md_docs_2getting__started.html)
2. On the gaming PC, open the Tailscale tray menu, choose **Preferences → Run unattended**, then select **Yes**. This brings up the private route before Windows sign-in. From the ThinkPad, run `tailscale ping <host>` with the host's Tailscale IP or MagicDNS name to check that route while the gaming PC is at the Windows sign-in screen. [Tailscale unattended mode](https://tailscale.com/docs/how-to/run-unattended)
3. Before relying on remote access, test **Desktop** from the ThinkPad after locking, signing out and restarting the host. Use the ThinkPad keyboard for Windows sign-in. After signing in, end the **Desktop** stream and start **GameVault Console**. If the sign-in screen is unavailable, check Tailscale reachability, the Sunshine service and the host display. Keep physical access available as a fallback. [Moonlight setup guide](https://github.com/moonlight-stream/moonlight-docs/wiki/Setup-Guide)

On a physically secured gaming PC where policy allows automatic sign-in, Microsoft Sysinternals **Autologon** is optional. Configure it yourself using Microsoft's tool on the host. Windows signs in with the configured account at startup, leaving its desktop accessible to anyone at the PC. Local administrators can recover the password from Windows. Select **Disable** in Autologon to restore manual startup sign-in. Later locks and preboot prompts still require their normal credentials. [Microsoft Sysinternals Autologon](https://learn.microsoft.com/en-us/sysinternals/downloads/autologon) · [Windows power states](https://learn.microsoft.com/en-us/windows/win32/power/system-power-states) · [BitLocker](https://learn.microsoft.com/en-us/windows/security/operating-system-security/data-protection/bitlocker/)

## Physical verification

On Windows Moonlight and your intended TV client, check the following with a physical controller.

1. Connect and reconnect a controller. Scroll the Library, Favorites, game details and an overflowing menu with the right stick. Check that focus stays put, that B cancels a confirmation, and that the D-pad and left stick still move between controls.
2. Launch one Steam, one Epic and one manual game. Exit each from inside the game and verify that the same Moonlight stream returns to fullscreen GameVault with focus on the game or its Play button.
3. Hold and release both stick buttons during a game. Test **Resume Game**, cancel a close, then confirm **Switch Game** and launch a second title in the same stream. Test any game-specific button overlap, exclusive fullscreen and save prompts.
4. With a game running, check **Exit GameVault**, cancel it, then confirm and verify that the game and Windows stay open. Check that the **Desktop** entry still works after disconnecting and reconnecting.
5. Verify lock, sign-out, sleep and cold boot separately with a client keyboard and physical access to the host. Test **Shut Down PC** only after saving work and confirming you can wake or power on the PC again.
