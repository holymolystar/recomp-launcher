// PortWatch (portwatch-vi.xyz): a fan-made tracker of the projects that try to run GTA VI on a PC. For a game with
// "PortWatch" in games.json the game page shows its ranking (how far each one is, its fps, whether PortWatch checked
// it itself or only has the project's own word), and the daily Mail letter about the game comes from it.
// Status only: the launcher installs none of these projects. The data is PortWatch's own open file,
// data/tracker.json, read at most every 3 hours and kept in portwatch.json for when there's no internet.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace RecompLauncher {

class PortWatchEntry {
    public string Name, Repo, Gpu, Summary;
    public double Progress, Fps;
    public bool Verified, Gone, Unsigned, Playable;
}

static class PortWatch {
    public const string Site = "https://portwatch-vi.xyz/", Feed = "https://portwatch-vi.xyz/data/tracker.json";
    static string CachePath { get { return Path.Combine(Paths.Root, "portwatch.json"); } }
    public static List<PortWatchEntry> Entries = new List<PortWatchEntry>();
    public static DateTime Updated = DateTime.MinValue;   // when PortWatch last refreshed its data
    static DateTime fetched = DateTime.MinValue; static bool busy, loaded;
    public static event Action Changed;

    // the cached copy at once, then a fresh one in the background when it's 3 hours old
    public static void Refresh() {
        if (!loaded) { loaded = true; try { if (File.Exists(CachePath)) Read(File.ReadAllText(CachePath, System.Text.Encoding.UTF8)); } catch { } }
        if (busy || (DateTime.Now - fetched).TotalHours < 3) return;
        busy = true;
        System.Threading.ThreadPool.QueueUserWorkItem(_ => {
            try {
                string text = Get();
                Read(text); fetched = DateTime.Now;
                try { File.WriteAllText(CachePath, text, new System.Text.UTF8Encoding(false)); } catch { }
                var c = Changed; if (c != null) c();
            } catch { fetched = DateTime.Now.AddHours(-2.5); }   // no internet: try again in half an hour
            busy = false;
        });
    }
    public static string Get() {
        System.Net.ServicePointManager.SecurityProtocol = System.Net.SecurityProtocolType.Tls12;
        var r = (System.Net.HttpWebRequest)System.Net.WebRequest.Create(Feed);
        r.UserAgent = "RecompLauncher"; r.Timeout = 20000;
        using (var resp = r.GetResponse()) using (var sr = new StreamReader(resp.GetResponseStream(), System.Text.Encoding.UTF8)) return sr.ReadToEnd();
    }
    public static void Read(string text) {
        var d = Json.Parse(text) as Dictionary<string, object>;
        if (d == null) return;
        DateTime up; if (DateTime.TryParse(Json.Str(d, "updated"), null, System.Globalization.DateTimeStyles.AdjustToUniversal | System.Globalization.DateTimeStyles.AssumeUniversal, out up)) Updated = up.ToLocalTime();
        var list = new List<PortWatchEntry>();
        object efforts; d.TryGetValue("efforts", out efforts);
        foreach (var e in ((efforts as System.Collections.IEnumerable) ?? new object[0]).Cast<object>().OfType<Dictionary<string, object>>()) {
            if (Json.Str(e, "tier") != "tracked") continue;   // the watchlist: nothing of GTA VI on screen yet
            var gta = Json.Obj(e, "gta");
            list.Add(new PortWatchEntry {
                Name = Json.Str(e, "name") ?? Json.Str(e, "id"), Repo = Json.Str(e, "repo"), Gpu = string.Join(" / ", Json.Strings(e, "gpu")), Summary = Json.Str(e, "summary"),
                Progress = ProgressOf(gta), Fps = Json.Num(gta, "fps"), Playable = Json.Num(gta, "playable") >= 1,
                Verified = Json.Str(e, "verification") == "portwatch",
                Gone = Json.Obj(e, "nuked") != null || Json.Bool(Json.Obj(e, "stats"), "missing"),
                // a download that can't be checked against its source code
                Unsigned = Json.Strings(e, "blockers").Concat(Json.Strings(e, "highlights")).Any(s => (s ?? "").IndexOf("unsigned", StringComparison.OrdinalIgnoreCase) >= 0)
            });
        }
        Entries = list.OrderByDescending(x => x.Progress).ToList();
    }
    // PortWatch's own scale: half for getting into the game (loads, boots, menu, in the world, playable), the other
    // half story 35, picture 25, fps 20 (30 fps is full) and stability 20
    static double ProgressOf(Dictionary<string, object> g) {
        if (g == null) return 0;
        double ladder = new[] { "loads", "boots", "menu", "world", "playable" }.Sum(k => Math.Min(1, Json.Num(g, k))) / 5 * 50;
        double rest = Json.Num(g, "story") * 35 + Json.Num(g, "render") * 25 + Math.Min(1, Json.Num(g, "fps") / 30) * 20 + Json.Num(g, "stability") * 20;
        return ladder + rest / 2;
    }
}

partial class Shell {
    StackPanel gpWatch;
    // under "You need" on the game page: PortWatch's top five that are still online
    void BuildPortWatchPanel(StackPanel right) {
        gpWatch = new StackPanel { Margin = new Thickness(2, 16, 0, 0), MaxWidth = 760, HorizontalAlignment = HorizontalAlignment.Left, Visibility = Visibility.Collapsed };
        right.Children.Insert(right.Children.IndexOf(gpNeeds) + 1, gpWatch);
        PortWatch.Changed += () => W.Dispatcher.BeginInvoke(new Action(() => { if (sel != null && sel.PortWatch && homePage == "game") UpdatePortWatchPanel(sel); }));
    }
    void UpdatePortWatchPanel(Game g) {
        if (gpWatch == null) return;
        gpWatch.Children.Clear();
        if (!g.PortWatch) { gpWatch.Visibility = Visibility.Collapsed; return; }
        gpWatch.Visibility = Visibility.Visible;
        PortWatch.Refresh();
        var head = new TextBlock { FontSize = 11, FontWeight = FontWeights.Bold, Foreground = Ui.Brush(Ui.Muted), Margin = new Thickness(0, 0, 0, 8), Cursor = Cursors.Hand, ToolTip = PortWatch.Site };
        head.Text = "ON PORTWATCH" + (PortWatch.Updated != DateTime.MinValue ? "  •  CHECKED " + Playtime.When(PortWatch.Updated).ToUpperInvariant() : "");
        head.MouseLeftButtonUp += (s, e) => { try { System.Diagnostics.Process.Start(PortWatch.Site); } catch { } };
        gpWatch.Children.Add(head);
        var top = PortWatch.Entries.Where(x => !x.Gone).Take(5).ToList();
        if (top.Count == 0) { gpWatch.Children.Add(new TextBlock { Text = "Looking it up...", FontSize = 13, Foreground = Ui.Brush(Ui.Muted) }); return; }
        int rank = 0;
        foreach (var x in top) {
            rank++;
            var row = new Grid { Margin = new Thickness(0, 0, 0, 6) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(26) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(58) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            Action<UIElement, int> put = (el, c) => { Grid.SetColumn(el, c); row.Children.Add(el); };
            put(new TextBlock { Text = rank.ToString(), FontSize = 14, FontFamily = Ui.Semi, Foreground = Ui.Brush("#E2457A") }, 0);
            put(new TextBlock { Text = Math.Round(x.Progress) + "%", FontSize = 14, FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Text) }, 1);
            var line = new WrapPanel();
            line.Children.Add(new TextBlock { Text = x.Name, FontSize = 14, FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Text), Margin = new Thickness(0, 0, 10, 0) });
            Action<string, string> tag = (text, color) => line.Children.Add(new Border { CornerRadius = new CornerRadius(9), BorderThickness = new Thickness(1), BorderBrush = Ui.Brush(color), Padding = new Thickness(7, 0, 7, 1), Margin = new Thickness(0, 1, 6, 0),
                Child = new TextBlock { Text = text, FontSize = 11, Foreground = Ui.Brush(color) } });
            tag(x.Verified ? "Verified by PortWatch" : "Own word only", x.Verified ? Ui.Teal : Ui.Muted);
            if (!string.IsNullOrEmpty(x.Gpu)) tag(x.Gpu, Ui.Muted);
            if (x.Fps > 0) tag(x.Fps + " fps", Ui.Muted);
            if (x.Repo == null) tag("No public code", Ui.Gold);
            if (x.Unsigned) tag("Unsigned download: build it yourself", Ui.Red);
            put(line, 2);
            row.ToolTip = (x.Repo != null ? "github.com/" + x.Repo + "\n\n" : "") + x.Summary;
            gpWatch.Children.Add(row);
        }
        gpWatch.Children.Add(new TextBlock { Text = "Just how far they are: the launcher installs none of these. Each needs your own copy of the game; only take a project from its own page on PortWatch, as copies with the same name are often malware.",
            FontSize = 12, Foreground = Ui.Brush(Ui.Muted), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 4, 0, 0), LineHeight = 17 });
    }

    // the daily letter for a PortWatch game: who leads and how far the top three are
    static string[] PortWatchLetter(Game g) {
        PortWatch.Read(PortWatch.Get());
        var top = PortWatch.Entries.Where(x => !x.Gone).Take(3).ToList();
        if (top.Count == 0) throw new Exception("no data");
        var lead = top[0];
        string title = g.Name + " on PortWatch: " + lead.Name + " leads with " + Math.Round(lead.Progress) + "%";
        var text = new System.Text.StringBuilder();
        text.Append("The top three: " + string.Join(", ", top.Select(x => x.Name + " " + Math.Round(x.Progress) + "%" + (x.Fps > 0 ? " (" + x.Fps + " fps)" : "") + (x.Verified ? ", verified" : ", own word only"))) + ". ");
        text.Append("PortWatch counts playable as halfway and the whole game finished as 100%. The launcher installs none of these; open the game page for more.");
        return new[] { "system", title, text.ToString() };
    }
}
}
