// Before you play: when a game starts, the launcher first looks whether everything it needs is there, and says what
// isn't instead of letting the game fail to start or crash:
//   - your own game files (the ones its setup copies in; NeedsFiles.cs)         stops it: Add your game files
//   - the Microsoft Visual C++ runtime (most recomps are built with it)          Get it (Microsoft's download)
//   - Vulkan in the graphics driver (most recomps draw with it)                  update the graphics driver
//   - room on the game's drive (saves, shader caches; under 2 GB free)           Storage
// A list page shows what's missing, each with what fixes it, and Start anyway when nothing stops it.
// Store games (Steam, Epic, GOG) and the launcher's own pages are left to themselves.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace RecompLauncher {

class GameIssue { public bool Stops; public string Title, Text, Glyph, C1, C2; public Action Fix; }

partial class Shell {
    string checkPassed;   // the game Start anyway was pressed for: it starts once without asking
    static bool? vcRuntime, vulkan;
    static bool VcRuntimeThere() {
        if (vcRuntime != null) return vcRuntime.Value;
        bool ok = false;
        foreach (var key in new[] { @"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64", @"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\X64" })
            try { using (var k = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(key)) if (k != null && Convert.ToInt32(k.GetValue("Installed", 0)) == 1) ok = true; } catch { }
        if (!ok) ok = File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "vcruntime140_1.dll"));
        vcRuntime = ok; return ok;
    }
    static bool VulkanThere() {
        if (vulkan == null) vulkan = File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "vulkan-1.dll"));
        return vulkan.Value;
    }
    List<GameIssue> GameChecks(Game g) {
        var l = new List<GameIssue>();
        if (g.App != null || g.ByStore || g.Free) return l;
        if (NeedsFiles(g))
            l.Add(new GameIssue { Stops = true, Glyph = "", C1 = "#e8453c", C2 = "#f2a33a", Title = "Your game files aren't there yet",
                Text = "You need: " + g.Needs, Fix = () => { CloseListPage(); OpenRomPicker(g); } });
        if (!VcRuntimeThere())
            l.Add(new GameIssue { Glyph = "", C1 = "#2f8fe0", C2 = "#57cbde", Title = "The Microsoft Visual C++ runtime is missing",
                Text = "Most recomps need it. A: Microsoft's download opens; run it, then start the game again.", Fix = () => { vcRuntime = null; Stores.Open("https://aka.ms/vs/17/release/vc_redist.x64.exe"); } });
        if (!VulkanThere())
            l.Add(new GameIssue { Glyph = "", C1 = "#7b4ce0", C2 = "#c49cff", Title = "Your graphics driver has no Vulkan",
                Text = "Most recomps draw with Vulkan. Update your graphics driver (NVIDIA, AMD or Intel's own site), then start the game again." });
        try {
            if (!string.IsNullOrEmpty(g.Dir) && Directory.Exists(g.Dir)) {
                var d = new DriveInfo(Path.GetPathRoot(g.Dir));
                if (d.AvailableFreeSpace < 2L * 1024 * 1024 * 1024)
                    l.Add(new GameIssue { Glyph = "", C1 = "#e8a51c", C2 = "#ffc94d", Title = "Little room left on " + d.Name.TrimEnd('\\'),
                        Text = Gb(d.AvailableFreeSpace) + " free. Saves and shader caches may not fit. A: Storage, to see what takes room.", Fix = () => { CloseListPage(); OpenStorage(); } });
            }
        } catch { }
        return l;
    }
    // true when the game may start now; else the list of what's missing is shown
    bool GameReady(Game g) {
        if (checkPassed == g.Id) { checkPassed = null; return true; }
        var issues = GameChecks(g);
        if (issues.Count == 0) return true;
        ShowGameChecks(g, issues);
        return false;
    }
    ListPage checkPage;
    void ShowGameChecks(Game g, List<GameIssue> issues) {
        if (checkPage == null) checkPage = MakeListPage("CheckPage", "BEFORE YOU PLAY", "", 620, null);
        checkPage.Fill = () => {
            checkPage.Title.Text = g.Name;
            bool stops = issues.Any(i => i.Stops);
            checkPage.Sub.Text = stops ? "Something it needs isn't there yet, so it doesn't start." : "It may not start, or not run well. You can start it anyway.";
            var rows = issues.Select(i => new ListRow { Glyph = i.Glyph, C1 = i.C1, C2 = i.C2, Title = i.Title, Text = i.Text, Bold = i.Stops, Do = i.Fix }).ToList();
            if (!stops) rows.Add(new ListRow { Glyph = "", C1 = "#3FB8A0", C2 = "#D9B45A", Title = "Start anyway", Do = () => { CloseListPage(); checkPassed = g.Id; PrimaryAction(g); } });
            rows.Add(new ListRow { Glyph = "", C1 = "#5b6670", C2 = "#8a959e", Title = "Not now", Do = CloseListPage });
            FillRows(checkPage, rows, "");
        };
        Sound.Play(Sfx.Bump);
        OpenListPage(checkPage);
    }
}
}
