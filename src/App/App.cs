// Cove (formerly Recomp Launcher): one console-style window for PC recomps and native ports. Shows the installed and latest release
// of each game, installs a game the first time, plays it, and updates one or all with one click. Works with a
// keyboard, mouse or any XInput controller.
// For testing: -Snapshot <png> writes a picture of the window and closes it (-SnapshotDelay ms); -PadScript
// "Right,Right,A" plays controller presses; -Full, -OpenNotes, -OpenSettings, -Search <text>, -Select <id> and
// -View row|grid|compact|list set the window up first.
using System;
using System.IO;
using System.Net;
using System.Windows;

namespace RecompLauncher {

class Args {
    public string Snapshot, Select, Search, PadScript, View, Theme, Online, Tv, Style;
    public int SnapshotDelay = 3000;
    public bool Full, OpenNotes, OpenSettings, DrawnIcons, Mouse, Restart;
    public static Args Parse(string[] a) {
        var r = new Args();
        for (int i = 0; i < a.Length; i++) {
            string k = a[i].TrimStart('-', '/').ToLowerInvariant();
            Func<string> next = () => i + 1 < a.Length ? a[++i] : null;
            switch (k) {
                case "snapshot": r.Snapshot = next(); break;
                case "snapshotdelay": int d; if (int.TryParse(next(), out d)) r.SnapshotDelay = d; break;
                case "select": r.Select = next(); break;
                case "search": r.Search = next(); break;
                case "padscript": r.PadScript = next(); break;
                case "view": r.View = next(); break;
                case "theme": r.Theme = next(); break;
                case "full": r.Full = true; break;
                case "mouse": r.Mouse = true; break;
                case "restart": r.Restart = true; break;   // the launcher reopening itself
                case "online": r.Online = next(); break;
                case "tv": r.Tv = next(); break;
                case "season": Season.Test = next(); break;   // test: a season for this run
                case "style": r.Style = next(); break;   // test: a launcher style for this run   // test: open TV & Movies at a section   // test: open a game's Online play page   // test: Mouse mode for this run, without saving it
                case "startup": r.Full = true; break;   // started with Windows: full screen on Home
                case "opennotes": r.OpenNotes = true; break;
                case "opensettings": r.OpenSettings = true; break;
                case "drawnicons": r.DrawnIcons = true; break;
            }
        }
        return r;
    }
}

static class Program {
    public static string InstanceKey;
    [STAThread]
    static int Main(string[] argv) {
        var args = Args.Parse(argv);
        string root = AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');
        Paths.Root = root;
        Paths.Logs = Path.Combine(root, "logs");
        Paths.Backups = Path.Combine(root, "backups");
        if (Brand.Forward(argv)) return 0;   // the old Recomp Launcher.exe: Cove.exe takes over
        // one launcher at a time (per folder): starting it again, as a TV's Moonlight does, brings the open one to
        // the front in full screen instead
        uint h = 2166136261; foreach (char ch in root.ToLowerInvariant()) { h ^= ch; h *= 16777619; }
        InstanceKey = "RecompLauncher-" + h.ToString("x8");
        bool first; var only = new System.Threading.Mutex(true, InstanceKey, out first);
        // reopening itself (a new theme or style): waits for the old window to close first
        if (!first && args.Restart) {
            try { first = only.WaitOne(20000); } catch (System.Threading.AbandonedMutexException) { first = true; }
        }
        if (!first && args.Snapshot == null) {
            try { using (var ev = System.Threading.EventWaitHandle.OpenExisting(InstanceKey + "-show")) ev.Set(); } catch { }
            return 0;
        }
        if (args.Snapshot == null) Brand.MoveOver();
        ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12;
        ServicePointManager.DefaultConnectionLimit = 8;
        IconX.SetCurrentProcessExplicitAppUserModelID("RecompLauncher.App");
        var app = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
        app.DispatcherUnhandledException += (s, e) => {
            try { File.AppendAllText(Path.Combine(Paths.Logs, "launcher-errors.txt"), DateTime.Now.ToString("o") + "  " + e.Exception + Environment.NewLine); } catch { }
            if (args.Snapshot != null) { e.Handled = true; Environment.Exit(3); }
            MessageBox.Show("Something went wrong: " + e.Exception.Message + "\n\nThe details are in logs\\launcher-errors.txt.", Brand.Name, MessageBoxButton.OK, MessageBoxImage.Error);
            e.Handled = true;
        };
        try {
            Directory.CreateDirectory(Paths.Logs);
            Catalog.Load(Path.Combine(root, "games.json"));
            Settings.Load(Path.Combine(root, "settings.json"));
            if (Settings.Get("Render") == "cpu") System.Windows.Media.RenderOptions.ProcessRenderMode = System.Windows.Interop.RenderMode.SoftwareOnly;   // Settings > Display > Rendering
            SteamGames.AddInstalled();   // your Steam library (Settings > General > Steam games)
            Stores.AddLibraries();       // Epic Games and GOG (Settings > General > Other stores)
            string style = Settings.Get("LauncherStyle"); Theme.Style = System.Linq.Enumerable.Any(LauncherStyles.All, x => x[0] == style) ? style : "glow";   // Glow is the standard
            if (args.Style != null) Theme.Style = args.Style;
            Theme.Use(Settings.Get("Theme"));
            Profiles.Load();
            int vol; if (int.TryParse(Settings.Get("SoundVolume"), out vol)) Sound.Volume = vol;
            if (args.View != null) Settings.Set("ViewMode", args.View);
            if (args.Theme != null) Theme.Use(args.Theme);
            Icons.DrawnOnly = args.DrawnIcons;
            ReleaseCache.Load(Path.Combine(root, "cache.json"));
            if (Playtime.Path == null) Playtime.Path = Path.Combine(root, "playtime.json");   // Profiles.Load picks the profile's
            Roms.Path = Path.Combine(root, "roms.json");
            var shell = new Shell(args);
            app.Startup += (s, e) => { };
            shell.Run();
            GC.KeepAlive(only);
            return 0;
        } catch (Exception e) {
            try { File.AppendAllText(Path.Combine(Paths.Logs, "launcher-errors.txt"), DateTime.Now.ToString("o") + "  " + e + Environment.NewLine); } catch { }
            MessageBox.Show(Brand.Name + " couldn't start: " + e.Message, Brand.Name, MessageBoxButton.OK, MessageBoxImage.Error);
            return 1;
        }
    }
}
}
