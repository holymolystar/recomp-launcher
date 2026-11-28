// The launcher's name: Cove (it was Recomp Launcher). Its program is Cove.exe, its pictures are in Pictures\Cove and
// it starts with Windows as "Cove". Moving over from the old name happens by itself, once:
//   - an installer update from Recomp Launcher 2.5 also puts Cove.exe in place as "Recomp Launcher.exe", so the old
//     version's update step, old shortcuts and old taskbar pins still open it; that copy only starts Cove.exe and
//     quits, and Cove.exe deletes it as soon as it can;
//   - Pictures\Recomp Launcher becomes Pictures\Cove; the launcher's own folders in %LOCALAPPDATA%\RecompLauncher
//     (browser, trailer, the game setups) move to %LOCALAPPDATA%\Cove. Only those: another program can live there too;
//   - the start-with-Windows entry "Recomp Launcher" becomes "Cove";
//   - on the TV, Sunshine's "Recomp Launcher" app becomes "Cove" (Streaming.cs).
// Left as they were, as nobody sees them and changing them would lose things: the app id (RecompLauncher.App, which
// taskbar pins use), the key that encrypts TV logins, and recomp-launcher.json in game folders.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;

namespace RecompLauncher {

static class Brand {
    public const string Name = "Cove";
    public const string Upper = "COVE";
    public const string Exe = "Cove.exe";
    const string OldName = "Recomp Launcher", OldExe = "Recomp Launcher.exe";
    public static string ExePath { get { return Path.Combine(Paths.Root, Exe); } }

    // Pictures\Cove (Pictures\Recomp Launcher while that couldn't be moved yet)
    public static string Pictures { get { return Pick(Environment.GetFolderPath(Environment.SpecialFolder.MyPictures), Name, OldName); } }
    // %LOCALAPPDATA%\Cove\<sub>: the browser's and trailers' data, game setup files (the old place while it couldn't move)
    static string LocalApp { get { return Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData); } }
    public static string Local(string sub) { return Pick(LocalApp, Path.Combine(Name, sub), Path.Combine("RecompLauncher", sub)); }
    static string Pick(string parent, string now, string old) {
        string n = Path.Combine(parent, now), o = Path.Combine(parent, old);
        return !Directory.Exists(n) && Directory.Exists(o) ? o : n;
    }

    // Started as the old "Recomp Launcher.exe" with Cove.exe beside it: starts Cove.exe with the same arguments
    public static bool Forward(string[] argv) {
        try {
            string me = Path.GetFileName(Process.GetCurrentProcess().MainModule.FileName);
            if (!me.Equals(OldExe, StringComparison.OrdinalIgnoreCase) || !File.Exists(ExePath)) return false;
            string args = string.Join(" ", argv.Select(a => a.Length > 0 && a.IndexOfAny(new[] { ' ', '"', '\t' }) < 0 ? a : "\"" + a.Replace("\"", "\\\"") + "\""));
            Process.Start(new ProcessStartInfo(ExePath, args) { UseShellExecute = false, WorkingDirectory = Paths.Root });
            return true;
        } catch { return false; }
    }

    // Once, at start: the old name's folders and start-up entry move over
    public static void MoveOver() {
        Move(Environment.GetFolderPath(Environment.SpecialFolder.MyPictures), OldName, Name);
        try {
            string oldData = Path.Combine(LocalApp, "RecompLauncher");
            if (Directory.Exists(oldData))
                foreach (var d in Directory.GetDirectories(oldData)) {
                    string n = Path.GetFileName(d);
                    if (n == "browser" || n == "trailer" || n.EndsWith("-setup")) { Directory.CreateDirectory(Path.Combine(LocalApp, Name)); Move(LocalApp, Path.Combine("RecompLauncher", n), Path.Combine(Name, n)); }
                }
        } catch { }
        try {
            using (var k = Microsoft.Win32.Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run")) {
                if (k.GetValue(OldName) != null) { k.DeleteValue(OldName); k.SetValue(Name, "\"" + ExePath + "\" -Full -Startup"); }
            }
        } catch { }
        // the old program (the installer's stand-in, or a copy left from before): gone once it has closed
        string old = Path.Combine(Paths.Root, OldExe);
        if (File.Exists(old) && File.Exists(ExePath))
            ThreadPool.QueueUserWorkItem(_ => {
                for (int i = 0; i < 20 && File.Exists(old); i++) { try { File.Delete(old); } catch { Thread.Sleep(1500); } }
            });
    }
    static void Move(string parent, string from, string to) {
        try {
            string o = Path.Combine(parent, from), n = Path.Combine(parent, to);
            if (Directory.Exists(o) && !Directory.Exists(n)) Directory.Move(o, n);
        } catch { }
    }
}
}
