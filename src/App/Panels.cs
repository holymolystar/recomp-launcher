// Overlays: What's new / Activity, Settings, Choose your game (with the NSP converter), Uninstall, and the file
// browser a controller uses instead of Windows' dialogs.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using System.Windows.Threading;

using Path = System.IO.Path;

namespace RecompLauncher {

class Toggle { public Grid Root; public Border Track; public Ellipse Knob; public bool On; public Action Changed; }
class FolderRow { public Game G; public string Key, Label, File; public bool New; public TextBox Box; public TextBlock Check; public Button Btn; }
class FbItem { public string Kind, Path, Name, Note; }

partial class Shell {
    FlowDocument notes, activity;
    Game notesFor;
    string tab = "notes";

    void BuildPanels() {
        notes = NewDoc(); activity = NewDoc();
        N<Button>("BtnNotesClose").Click += (s, e) => CloseNotes();
        N<Rectangle>("NotesDim").MouseLeftButtonDown += (s, e) => CloseNotes();
        N<Grid>("TabNotes").MouseLeftButtonUp += (s, e) => { if (tab != "notes") SetTab("notes"); };
        N<Grid>("TabActivity").MouseLeftButtonUp += (s, e) => { if (tab != "activity") SetTab("activity"); };
        BuildSettings();
        BuildUninstall();
        BuildRomPicker();
        BuildFileBrowser();
    }

    // ---------- release notes and activity ----------
    static FlowDocument NewDoc() {
        return new FlowDocument { FontFamily = new FontFamily("Segoe UI Variable Text, Segoe UI"), FontSize = 13, Foreground = Ui.Brush("#C9CCC8"),
            PagePadding = new Thickness(12, 0, 12, 6), TextAlignment = TextAlignment.Left };
    }
    static void AddInlines(Paragraph p, string line, string color = null) {
        line = Regex.Replace(line, @"\[([^\]]+)\]\([^)]+\)", "$1").Replace("`", "");
        var parts = Regex.Split(line, @"\*\*");
        for (int i = 0; i < parts.Length; i++) {
            if (parts[i].Length == 0) continue;
            var r = new Run(parts[i]);
            if (i % 2 == 1) { r.FontWeight = FontWeights.SemiBold; r.Foreground = Ui.Brush(Ui.Text); }
            if (color != null) r.Foreground = Ui.Brush(color);
            p.Inlines.Add(r);
        }
    }
    void FillNotes(Game g) {
        notesFor = g;
        notes.Blocks.Clear(); notesFolds.Clear();
        var date = N<TextBlock>("NotesDate"); date.Text = "";
        if (g.Latest == null) {
            var p = new Paragraph();
            AddInlines(p, g.State == State.Checking || lookingUp == g ? "Loading the release notes..." : "Couldn't load the release notes.", Ui.Muted);
            notes.Blocks.Add(p); return;
        }
        var missed = Versions.Missed(g.Latest, g.Inst);
        date.Text = g.Latest.Tag + (NoteDate(g.Latest) != "" ? "  \u2022  " + NoteDate(g.Latest) : "") + (missed.Count > 1 ? "  \u2022  " + missed.Count + " updates" : "");
        if (missed.Count == 1) { AddNoteLines(notes.Blocks, g.Latest.Notes, g, null); return; }
        // several versions since the one installed: all their notes, newest first; the newest open, the rest folded
        // to one line each (click, or A on a controller, opens them all)
        var intro = new Paragraph { Margin = new Thickness(0, 0, 0, 12) };
        AddInlines(intro, "You have " + g.Inst.Label + ". There are " + missed.Count + " updates since then, newest first.", Ui.Muted);
        notes.Blocks.Add(intro);
        notesFolds.Clear();
        for (int i = 0; i < missed.Count; i++) {
            var rel = missed[i];
            var body = new Section();
            AddNoteLines(body.Blocks, rel.Notes, g, null);
            if (body.Blocks.Count == 0) body.Blocks.Add(new Paragraph(new Run("No notes for this version.") { Foreground = Ui.Brush(Ui.Muted) }));
            int changes = Regex.Matches(rel.Notes ?? "", @"(?m)^\s*[-*]\s+").Count;
            var head = new Paragraph { Margin = new Thickness(0, i == 0 ? 0 : 18, 0, 8), Cursor = Cursors.Hand, FontSize = 15.5, FontWeight = FontWeights.SemiBold };
            var arrow = new Run(i == 0 ? "\u25be  " : "\u25b8  ") { Foreground = Ui.Brush(g.Accent) };
            head.Inlines.Add(arrow);
            head.Inlines.Add(new Run(rel.Tag) { Foreground = Ui.Brush(Ui.Text) });
            head.Inlines.Add(new Run("   " + NoteDate(rel) + (changes > 0 ? "  \u2022  " + changes + (changes == 1 ? " change" : " changes") : "")) { Foreground = Ui.Brush(Ui.Muted), FontSize = 12.5, FontWeight = FontWeights.Normal });
            notes.Blocks.Add(head);
            var fold = new object[] { head, body, arrow };
            notesFolds.Add(fold);
            if (i == 0) notes.Blocks.InsertAfter(head, body);
            head.MouseLeftButtonUp += (s, e) => ToggleFold(fold, !notes.Blocks.Contains(body));
        }
    }
    readonly List<object[]> notesFolds = new List<object[]>();   // (heading, notes, arrow) per version
    void ToggleFold(object[] f, bool open) {
        var head = (Paragraph)f[0]; var body = (Section)f[1];
        bool isOpen = notes.Blocks.Contains(body);
        if (open && !isOpen) notes.Blocks.InsertAfter(head, body);
        else if (!open && isOpen) notes.Blocks.Remove(body);
        ((Run)f[2]).Text = open ? "\u25be  " : "\u25b8  ";
    }
    // A on a controller: every version open, or back to only the newest
    void ToggleAllNotes() {
        if (notesFolds.Count < 2) return;
        bool openAll = notesFolds.Skip(1).Any(f => !notes.Blocks.Contains((Section)f[1]));
        for (int i = 0; i < notesFolds.Count; i++) ToggleFold(notesFolds[i], i == 0 || openAll);
        Sound.Play(openAll ? Sfx.Open : Sfx.Back);
        SetHints();
    }
    static string NoteDate(Release r) { DateTime d; return DateTime.TryParse(r.Date, out d) ? d.ToLocalTime().ToString("MMM d, yyyy") : ""; }
    void AddNoteLines(BlockCollection blocks, string text, Game g, object unused) {
        foreach (var raw in (text ?? "").Replace("\r", "").Split('\n')) {
            // GitHub's notes can hold HTML (<details>, <b>) and code fences: shown as plain text
            string line = Regex.Replace(raw, @"<[^>]+>", "").Replace("&nbsp;", " ").Replace("&amp;", "&").Replace("&lt;", "<").Replace("&gt;", ">").TrimEnd();
            if (line.Trim().Length == 0 || Regex.IsMatch(line, @"^>\s*\[!") || Regex.IsMatch(line, @"^\s*```")) continue;
            var p = new Paragraph { Margin = new Thickness(0, 0, 0, 6) };
            Match m;
            if ((m = Regex.Match(line, @"^#{1,6}\s+(.*)")).Success) { p.Margin = new Thickness(0, 10, 0, 6); p.FontSize = 14.5; p.FontWeight = FontWeights.SemiBold; AddInlines(p, m.Groups[1].Value, g.Accent); }
            else if ((m = Regex.Match(line, @"^\s*[-*]\s+(.*)")).Success) {
                p.Margin = new Thickness(16, 0, 0, 6); p.TextIndent = -14;
                p.Inlines.Add(new Run("\u2022   ") { Foreground = Ui.Brush(g.Accent) });
                AddInlines(p, m.Groups[1].Value);
            } else if ((m = Regex.Match(line, @"^>\s?(.*)")).Success) AddInlines(p, m.Groups[1].Value, Ui.Muted);
            else AddInlines(p, line);
            blocks.Add(p);
        }
    }
    void Log(string text, string color = null) {
        // finished installs and updates also show by the clock while the launcher waits in the tray
        if (color == Ui.Teal && text != null && (text.Contains(" updated to ") || text.Contains(" is installed"))) Notify(Brand.Name, text);
        var p = new Paragraph { Margin = new Thickness(0, 0, 0, 4) };
        p.Inlines.Add(new Run(DateTime.Now.ToString("HH:mm:ss") + "    ") { Foreground = Ui.Brush(Ui.Dim), FontSize = 11.5 });
        var r = new Run(text ?? ""); if (color != null) r.Foreground = Ui.Brush(color);
        p.Inlines.Add(r);
        activity.Blocks.Add(p);
        if (tab == "activity") p.BringIntoView();
    }
    void SetTab(string which) {
        tab = which; bool on = which == "notes";
        N<TextBlock>("TabNotesText").Foreground = Ui.Brush(on ? Ui.Text : Ui.Dim);
        N<TextBlock>("TabActivityText").Foreground = Ui.Brush(on ? Ui.Dim : Ui.Text);
        N<Border>("TabNotesLine").BeginAnimation(UIElement.OpacityProperty, Anim(on ? 1 : 0, 200));
        N<Border>("TabActivityLine").BeginAnimation(UIElement.OpacityProperty, Anim(on ? 0 : 1, 200));
        N<TextBlock>("NotesDate").Visibility = on ? Visibility.Visible : Visibility.Collapsed;
        var v = N<FlowDocumentScrollViewer>("Viewer");
        v.Document = on ? notes : activity;
        v.BeginAnimation(UIElement.OpacityProperty, Anim(1, 250, 0));
        if (!on && activity.Blocks.LastBlock != null) activity.Blocks.LastBlock.BringIntoView();
    }
    Game lookingUp;
    void OpenNotes(string which) {
        var g = sel;
        // a game that isn't installed isn't checked at start: its notes are looked up now
        if (g.Latest == null && g.State == State.Missing && lookingUp != g) {
            lookingUp = g;
            Lookup(g, (r, err) => {
                lookingUp = null;
                if (r != null && r.Tag != null) { g.Latest = r; UpdateViews(); }
                if (notesFor == g) FillNotes(g);
            });
        }
        if (notesFor != g) FillNotes(g);
        if (which != null) SetTab(which);
        var layer = N<Grid>("NotesLayer");
        if (layer.Visibility == Visibility.Visible) return;
        Sound.Play(Sfx.Open);
        layer.Visibility = Visibility.Visible;
        layer.BeginAnimation(UIElement.OpacityProperty, Anim(1, 200, 0));
        var panel = N<Border>("NotesPanel");
        ((TranslateTransform)panel.RenderTransform).BeginAnimation(TranslateTransform.XProperty, Anim(0, 380, panel.Width));
        HideRing(); SetHints();
    }
    void CloseNotes() {
        var layer = N<Grid>("NotesLayer");
        if (layer.Visibility != Visibility.Visible) return;
        Sound.Play(Sfx.Back);
        var a = Anim(0, 200, null, EasingMode.EaseIn);
        a.Completed += (s, e) => { layer.Visibility = Visibility.Collapsed; SetHints(); QueueRing(); };
        layer.BeginAnimation(UIElement.OpacityProperty, a);
        var panel = N<Border>("NotesPanel");
        ((TranslateTransform)panel.RenderTransform).BeginAnimation(TranslateTransform.XProperty, Anim(panel.Width, 260, null, EasingMode.EaseIn));
    }

    // ---------- overlay cards ----------
    void ShowCard(string layer, string card) {
        var l = N<Grid>(layer);
        if (l.Visibility != Visibility.Visible) Sound.Play(Sfx.Open);
        l.Visibility = Visibility.Visible;
        l.BeginAnimation(UIElement.OpacityProperty, Anim(1, 220, 0));
        var tg = (TransformGroup)N<Border>(card).RenderTransform;
        var sc = (ScaleTransform)tg.Children[0];
        sc.BeginAnimation(ScaleTransform.ScaleXProperty, Anim(1, 380, 0.94)); sc.BeginAnimation(ScaleTransform.ScaleYProperty, Anim(1, 380, 0.94));
        ((TranslateTransform)tg.Children[1]).BeginAnimation(TranslateTransform.YProperty, Anim(0, 380, 18));
        HideRing(); SetHints();
    }
    void HideCard(string layer, string card) {
        var l = N<Grid>(layer);
        Sound.Play(Sfx.Back);
        var a = Anim(0, 180, null, EasingMode.EaseIn);
        a.Completed += (s, e) => { l.Visibility = Visibility.Collapsed; SetHints(); QueueRing(); };
        l.BeginAnimation(UIElement.OpacityProperty, a);
        ((TranslateTransform)((TransformGroup)N<Border>(card).RenderTransform).Children[1]).BeginAnimation(TranslateTransform.YProperty, Anim(12, 180, null, EasingMode.EaseIn));
    }
    Button MakeButton(string text, double h = 38) {
        return new Button { Style = (Style)W.FindResource("Btn"), Content = text, Height = h, FontSize = 13, Padding = new Thickness(16, 0, 16, 0), Margin = new Thickness(8, 0, 0, 0) };
    }

    // ---------- switches ----------
    Toggle NewToggle(string label, string desc) {
        var row = new Grid { Margin = new Thickness(0, 6, 0, 6), Background = Ui.Brush("#00000000"), Cursor = Cursors.Hand };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 16, 0) };
        text.Children.Add(new TextBlock { Text = label, FontSize = 13, TextTrimming = TextTrimming.CharacterEllipsis, ToolTip = label, FontFamily = Ui.Semi });
        if (!string.IsNullOrEmpty(desc)) text.Children.Add(new TextBlock { Text = desc, FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), TextWrapping = TextWrapping.Wrap });
        var knob = new Ellipse { Width = 18, Height = 18, Fill = Ui.Brush("#F2EFE6"), HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(3, 0, 0, 0), RenderTransform = new TranslateTransform() };
        var track = new Border { Width = 44, Height = 24, CornerRadius = new CornerRadius(12), VerticalAlignment = VerticalAlignment.Center, Child = knob };
        Grid.SetColumn(track, 1);
        row.Children.Add(text); row.Children.Add(track);
        var t = new Toggle { Root = row, Track = track, Knob = knob };
        row.Tag = t;
        row.MouseLeftButtonUp += (s, e) => SetToggle(t, !t.On, false);
        SetToggle(t, false, true);
        return t;
    }
    void SetToggle(Toggle t, bool on, bool now) {
        t.On = on;
        t.Track.Background = Ui.Brush(on ? Ui.Teal : "#2A3640");
        ((TranslateTransform)t.Knob.RenderTransform).BeginAnimation(TranslateTransform.XProperty, Anim(on ? 20 : 0, now ? 0 : 180));
        if (!now) Sound.Play(on ? Sfx.ToggleOn : Sfx.ToggleOff);
        if (t.Changed != null && !now) t.Changed();
    }

    // ---------- settings ----------
    Toggle optFull, optStartup, optAuto;
    string autoHideWas, storesWas, renderWas, monitorWas;
    PasswordBox tokenBox, steamKeyBox; TextBlock tokenCheck, remoteInfo; TextBox discordBox; Image remoteQr;
    void FillRemoteInfo() {
        remoteInfo.Inlines.Clear();
        remoteInfo.Inlines.Add(new System.Windows.Documents.Run("On your phone, open  "));
        remoteInfo.Inlines.Add(new System.Windows.Documents.Run(RemoteAddress()) { FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Teal) });
        remoteInfo.Inlines.Add(new System.Windows.Documents.Run("   PIN  "));
        remoteInfo.Inlines.Add(new System.Windows.Documents.Run(RemotePin()) { FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Teal) });
        remoteInfo.Inlines.Add(new System.Windows.Documents.Run("\nor scan this with your phone's camera:") { Foreground = Ui.Brush(Ui.Muted), FontSize = 12 });
        string addr = RemoteAddress();
        remoteQr.Source = addr.StartsWith("http") ? QrCode.Picture(addr + "/?pin=" + RemotePin()) : null;
    }
    readonly Dictionary<string, Toggle> showToggles = new Dictionary<string, Toggle>();
    readonly List<FolderRow> folderRows = new List<FolderRow>();
    StackPanel showButtons, libStores; UniformGrid showGrid; TextBox libSearch; TextBlock libCount; string libStore = "all";
    readonly List<FrameworkElement> extraStops = new List<FrameworkElement>();   // more buttons the controller can reach
    // Settings > Library: only the switches of the games that match the search and the store picked
    // the games (and the launcher's pages) Settings > Library lists: not Home's folders (Folders.cs)
    IEnumerable<Game> LibGames() { return Games.Where(g => showToggles.ContainsKey(g.Id)); }
    void FilterLibrary() {
        if (showGrid == null) return;
        string q = libSearch.Text.Trim();
        int n = 0;
        foreach (var g in LibGames()) {
            bool on = (libStore == "all" || StoreOf(g) == libStore) && (q.Length == 0 || g.Name.IndexOf(q, StringComparison.CurrentCultureIgnoreCase) >= 0);
            showToggles[g.Id].Root.Visibility = on ? Visibility.Visible : Visibility.Collapsed;
            if (on) n++;
        }
        foreach (Button b in libStores.Children) {
            bool picked = (string)b.Tag == libStore;
            if (picked) { b.Background = Ui.Brush(Ui.Teal); b.Foreground = Ui.Brush(Theme.Current.Light ? "#ffffff" : "#0A0E11"); }
            else { b.ClearValue(Control.BackgroundProperty); b.ClearValue(Control.ForegroundProperty); }
        }
        libCount.Text = n + (n == 1 ? " game" : " games");
    }
    static string StartupLink { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Startup), Brand.Name + ".lnk"); } }
    TextBlock Heading(string text, bool first) {
        return new TextBlock { Text = text, FontSize = 10.5, FontWeight = FontWeights.Bold, Foreground = Ui.Brush(Ui.Teal), Margin = new Thickness(0, first ? 4 : 18, 0, 4) };
    }
    void BuildSettings() {
        var rows = SetSection("Theme", "\uE790", "Pick a look. The launcher reopens with it when you save.");
        rows.Children.Add(Heading("LAUNCHER STYLE", true));
        rows.Children.Add(StyleRow());   // Console, Channels, Cinema (Styles.cs)
        rows.Children.Add(Heading("THEMES IN THIS STYLE", false));
        themeGrid = new UniformGrid { Columns = 3 };
        foreach (var th in Theme.All.Where(t => t.Style == Theme.Style)) themeGrid.Children.Add(ThemeSwatch(th));
        rows.Children.Add(themeGrid);
        rows.Children.Add(ChoiceRow("Seasons", "Seasons on Home", "Snow in winter, blossom in spring, fireflies in summer, leaves in autumn, confetti at New Year; a sleigh bell in the sounds in December.", 0, new[] { "on", "off" }, new[] { "On", "Off" }));
        rows = SetSection("General", "\uE713", "What happens when a game starts, how the launcher opens, and update checks.");
        rows.Children.Add(ChoiceRow("OnPlay", "When a game starts", "Play time is counted either way. In the tray the launcher uses almost no memory, and it comes back by itself when the game closes.", 1,
            new[] { "stay", "close", "tray" }, new[] { "Stay open", "Close", "Wait in the tray" }));
        optFull = NewToggle("Open in full screen", "F11, the full screen button or View on a controller switch it any time.");
        optStartup = NewToggle("Start with Windows, as your console", "Opens full screen on Home straight after you sign in, like a console. Windows' usual few seconds' wait before startup apps is turned off.");
        optAuto = NewToggle("Check for updates every 3 hours", "While the launcher is open. Only installed games are checked.");
        foreach (var t in new[] { optStartup, optAuto }) rows.Children.Add(t.Root);   // full screen is under Display
        rows.Children.Add(ChoiceRow("AskWho", "Ask who's playing", "With more than one profile. Each game: before a game starts, so it always starts with the right player's saves. At start: once, when the launcher opens. Never: it stays the profile used last (LB on Home switches).", 0,
            new[] { "game", "start", "never" }, new[] { "Each game", "At start", "Never" }));
        rows.Children.Add(ChoiceRow("InputMode", "Controls", "Controller: made for a controller, with its buttons named along the bottom. Mouse: the same screens, but the bar along the bottom is always there as buttons to click, the item under the pointer is the picked one, and the mouse wheel moves along Home's row. A controller keeps working either way.", 0,
            new[] { "pad", "mouse" }, new[] { "Controller", "Mouse" }));
        rows.Children.Add(ChoiceRow("TvApp", "TV & Movies", "The TV & Movies centre on Home: your own TV provider's channels, guide and films. Off takes it away (what you set up in it is kept). The launcher opens again.", 0,
            new[] { "on", "off" }, new[] { "On", "Off" }));
        // the weather: a town, and the unit
        var wrow = new Grid { Margin = new Thickness(0, 8, 0, 8) };
        wrow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) }); wrow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(220) });
        var wtext = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 16, 0) };
        wtext.Children.Add(new TextBlock { Text = "Weather", FontSize = 13, FontFamily = Ui.Semi });
        wtext.Children.Add(new TextBlock { Text = "Your town, for the weather by the clock on Home (from Open-Meteo, free, no account). Empty: no weather.", FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), TextWrapping = TextWrapping.Wrap });
        wrow.Children.Add(wtext);
        weatherBox = new TextBox { Height = 34, FontSize = 13, Padding = new Thickness(8, 0, 8, 0), VerticalContentAlignment = VerticalAlignment.Center,
            Background = Ui.Brush("#0A0E11"), Foreground = Ui.Brush(Ui.Text), BorderBrush = Ui.Brush("#26333C"), CaretBrush = Ui.Brush(Ui.Text) };
        Grid.SetColumn(weatherBox, 1); wrow.Children.Add(weatherBox);
        rows.Children.Add(wrow);
        rows.Children.Add(ChoiceRow("WeatherUnit", "Temperature in", "", 0, new[] { "c", "f" }, new[] { "°C", "°F" }));
        rows.Children.Add(ChoiceRow("HomeStrollers", "Characters on Home", "Now and then a profile's character strolls along the bottom of Home.", 0,
            new[] { "on", "off" }, new[] { "On", "Off" }));
        rows.Children.Add(ChoiceRow("HomeFolders", "Home in folders", "For a big library: Home's row holds a folder for each console (GBA, NDS, Switch...), sorted by themselves, with your favourites on their own before them. A opens a folder, B goes back.", 0,
            new[] { "off", "on" }, new[] { "Off", "On" }));
        rows.Children.Add(ChoiceRow("TilePreviews", "Tile previews", "The picked game's picture slowly zooms; a Steam game's trailer plays in its tile, silent.", 0,
            new[] { "on", "off" }, new[] { "On", "Off" }));
        rows.Children.Add(ChoiceRow("BreakAfter", "Break reminder", "A gentle note in the corner of the screen after this long playing, and again each time that much more has passed.", 0,
            new[] { "off", "30", "60", "90", "120" }, new[] { "Off", "30 min", "1 h", "1 h 30", "2 h" }));
        rows.Children.Add(ChoiceRow("Screensaver", "Screensaver", "After this long untouched on Home, the screen dims to a clock. Any button wakes it.", 2,
            new[] { "off", "3", "5", "10" }, new[] { "Off", "3 min", "5 min", "10 min" }));
        rows.Children.Add(ChoiceRow("SaverPictures", "Screensaver shows", "Your screenshots from the Album, one after another (the lights when there are none yet), or the drifting lights.", 0, new[] { "on", "off" }, new[] { "Your screenshots", "Lights" }));
        rows.Children.Add(ChoiceRow("StartAnim", "Start-up animation", "The logo and a short chime as the launcher opens (about a second; a click or any key skips it).", 0,
            new[] { "on", "off" }, new[] { "On", "Off" }));
        rows.Children.Add(ChoiceRow("SteamLibrary", "Steam games", "Your library: every game you own on Steam gets a tile in All games (installed ones on Home too), installed and started through Steam. The launcher reopens when you save a change here.", 0,
            new[] { "library", "installed", "listed" }, new[] { "Your library", "Installed", "Only the launcher's" }));
        rows.Children.Add(ChoiceRow("OtherStores", "Epic Games and GOG", "Your Epic Games library and your installed GOG games, each in a group of their own, installed and started through their store. The launcher reopens when you save a change here.", 0,
            new[] { "on", "off" }, new[] { "Show", "Hide" }));
        // the controller browser's browser, when more than one is installed
        var browsers = InstalledBrowsers();
        if (browsers.Count > 1) rows.Children.Add(ChoiceRow("Browser", "Browser", "Which browser the Browser button on Home opens. The controller works any of them like a mouse.", 0,
            browsers.Select(b => b[0]).ToArray(), browsers.Select(b => b[1]).ToArray()));
        rows.Children.Add(ChoiceRow("StoreAutoHide", "Store library games", "Hidden: games from your Steam, Epic and GOG libraries stay out of sight until you turn one on in Settings > Library (the store games the launcher lists itself, like Putt-Putt and Subnautica, always show).", 0,
            new[] { "auto", "show" }, new[] { "Hidden", "Shown" }));
        rows.Children.Add(ChoiceRow("StoreWindows", "Store windows", "When a Steam, Epic or GOG game starts, their own windows often pop up over it. Hide: the launcher minimises them for the first 30 seconds, so the game is in front.", 0,
            new[] { "hide", "leave" }, new[] { "Hide", "Leave" }));
        rows.Children.Add(LauncherUpdateRow());
        rows = SetSection("Display", "\uE7F4", "Which screen, how big, how sharp, how much moves.");
        // the screens Windows has, as "1: 2560 x 1440 (main)"
        var screens = System.Windows.Forms.Screen.AllScreens;
        if (screens.Length > 1)
            rows.Children.Add(ChoiceRow("Monitor", "Monitor", "The screen the launcher opens on (and goes full screen on). Automatic: where it was last.", 0,
                new[] { "auto" }.Concat(screens.Select(x => x.DeviceName)).ToArray(),
                new[] { "Automatic" }.Concat(screens.Select((x, i) => (i + 1) + ": " + x.Bounds.Width + " \u00D7 " + x.Bounds.Height + (x.Primary ? " (main)" : ""))).ToArray()));
        rows.Children.Add(optFull.Root);
        rows.Children.Add(ChoiceRow("TvMode", "Big screen (TV) mode", "Everything a quarter bigger, to read from across the room. Automatic: in full screen.", 0,
            new[] { "off", "auto", "on" }, new[] { "Off", "Automatic", "On" }));
        rows.Children.Add(ChoiceRow("UiScale", "Interface size", "Everything in the launcher, bigger or smaller (Big screen mode adds a quarter on top).", 1,
            new[] { "90", "100", "110", "125", "150" }, new[] { "Smaller", "Normal", "Larger", "Large", "Largest" }));
        rows.Children.Add(ChoiceRow("ArtQuality", "Picture quality", "How sharp the games' pictures are drawn. High: double resolution, for 4K screens and TVs. Low: half, for less memory.", 1,
            new[] { "low", "normal", "high" }, new[] { "Low", "Normal", "High" }));
        rows.Children.Add(ChoiceRow("Motion", "Motion", "Reduced: no drifting light behind the games, no slow zoom on the picked tile, no strolling characters.", 0,
            new[] { "full", "reduced" }, new[] { "Full", "Reduced" }));
        rows.Children.Add(ChoiceRow("Render", "Rendering", "Graphics card: smooth and light on the processor. Processor: for an old or troublesome graphics driver. The launcher reopens when you save a change here.", 0,
            new[] { "gpu", "cpu" }, new[] { "Graphics card", "Processor" }));

        rows = SetSection("Sound", "\uE767", "Little sounds as you move around, and Home's music.");
        SoundRows(rows);
        MusicRows(rows);   // Home music: on or off, the tune, its volume (HomeMusic.cs)
        rows = SetSection("Controller", "\uE7FC", "Xbox, PlayStation and Switch Pro controllers: button names, which button picks, and how it moves.");
        BuildPadSection(rows);

        rows = SetSection("GitHub token", "\uE72E", "Optional: more update checks an hour.");
        rows.Children.Add(new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), Margin = new Thickness(0, 0, 0, 8),
            Text = "Without one, GitHub allows 60 update checks an hour, and some games then show \"Couldn't check\". With a token it's 5,000. Make one at github.com: your picture > Settings > Developer settings > Personal access tokens > Fine-grained tokens > Generate new token. Give it any name, Repository access: Public repositories, no permissions. Generate it, copy it, paste it here. It can't change anything on your account." });
        tokenBox = new PasswordBox { Height = 38, FontSize = 13, Padding = new Thickness(10, 0, 10, 0), VerticalContentAlignment = VerticalAlignment.Center,
            Background = Ui.Brush("#0A0E11"), Foreground = Ui.Brush(Ui.Text), BorderBrush = Ui.Brush("#26333C"), CaretBrush = Ui.Brush(Ui.Text) };
        tokenBox.LostKeyboardFocus += (s, e) => TestToken();
        var site = MakeButton("Open GitHub");
        tokenSite = site;
        site.Click += (s, e) => { try { System.Diagnostics.Process.Start("https://github.com/settings/personal-access-tokens/new"); } catch { } };
        var tl = new Grid();
        tl.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) }); tl.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(site, 1); tl.Children.Add(tokenBox); tl.Children.Add(site);
        rows.Children.Add(tl);
        tokenCheck = new TextBlock { FontSize = 11.5, Margin = new Thickness(2, 6, 0, 0), TextWrapping = TextWrapping.Wrap };
        rows.Children.Add(tokenCheck);

        rows = SetSection("Friends", "\uE716", "Friend codes, and what your friends are playing.");
        friendsStatus = new TextBlock { FontSize = 13, FontFamily = Ui.Semi, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, 8), Text = "Add friends by their code in Friends on Home, and see what they're playing." };
        rows.Children.Add(friendsStatus);
        rows.Children.Add(ChoiceRow("FriendsShare", "Show what I'm playing", "Off: friends only see that you're online.", 0, new[] { "on", "off" }, new[] { "On", "Off" }));
        friendsCodeText = new TextBlock { FontSize = 13, FontFamily = Ui.Semi, Margin = new Thickness(0, 8, 0, 0), TextWrapping = TextWrapping.Wrap };
        rows.Children.Add(friendsCodeText);
        rows = SetSection("Steam achievements", "", "Optional: all of a Steam game's achievements, not only the ones Steam keeps on this PC.");
        rows.Children.Add(new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), Margin = new Thickness(0, 0, 0, 8),
            Text = "Steam shares all achievements with a Web API key of your own. Sign in at steamcommunity.com/dev/apikey, type any domain name (localhost is fine), agree, and copy the key here. It only reads what your profile and your friends' profiles show; keep it to yourself like a password." });
        steamKeyBox = new PasswordBox { Height = 38, FontSize = 13, Padding = new Thickness(10, 0, 10, 0), VerticalContentAlignment = VerticalAlignment.Center,
            Background = Ui.Brush("#0A0E11"), Foreground = Ui.Brush(Ui.Text), BorderBrush = Ui.Brush("#26333C"), CaretBrush = Ui.Brush(Ui.Text) };
        var keySite = MakeButton("Open Steam");
        keySite.Click += (s, e) => Stores.Open("https://steamcommunity.com/dev/apikey");
        var kl = new Grid();
        kl.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) }); kl.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        extraStops.Add(keySite); Grid.SetColumn(keySite, 1); kl.Children.Add(steamKeyBox); kl.Children.Add(keySite);
        rows.Children.Add(kl);

        rows = SetSection("Phone remote", "\uE8EA", "Start and close games from your phone, on the same Wi-Fi.");
        rows.Children.Add(ChoiceRow("PhoneRemote", "Phone remote", "A page for your phone's browser: your installed games, tap one to start it on the PC, or close the game that's running. Windows asks once whether the launcher may use the network: allow it on private networks.", 1,
            new[] { "on", "off" }, new[] { "On", "Off" }));
        remoteInfo = new TextBlock { FontSize = 13, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 10, 0, 8) };
        rows.Children.Add(remoteInfo);
        // scan it with the phone's camera: the address with the PIN in it, so nothing needs typing
        remoteQr = new Image { Width = 170, Height = 170, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 0, 0, 10) };
        RenderOptions.SetBitmapScalingMode(remoteQr, BitmapScalingMode.NearestNeighbor);
        rows.Children.Add(remoteQr);
        var newPin = MakeButton("New PIN", 34); newPin.HorizontalAlignment = HorizontalAlignment.Left;
        newPin.Click += (s, e) => { NewRemotePin(); FillRemoteInfo(); Sound.Play(Sfx.Select); };
        rows.Children.Add(newPin); extraStops.Add(newPin);

        rows = SetSection("Discord", "\uE8BD", "Optional: show what you play on your Discord profile.");
        rows.Children.Add(new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), Margin = new Thickness(0, 0, 0, 8),
            Text = "While a game from the launcher runs, Discord shows \"Playing " + Brand.Name + "\" with the game's name, for how long, and its picture. Discord needs an application of your own for this: at discord.com/developers/applications press New Application, name it Recomp Launcher (that name is what Discord shows), create it, and copy its Application ID here. Discord has to be open on this PC." });
        discordBox = new TextBox { Height = 38, FontSize = 13, Padding = new Thickness(10, 0, 10, 0), VerticalContentAlignment = VerticalAlignment.Center,
            Background = Ui.Brush("#0A0E11"), Foreground = Ui.Brush(Ui.Text), BorderBrush = Ui.Brush("#26333C"), CaretBrush = Ui.Brush(Ui.Text) };
        var dSite = MakeButton("Open Discord");
        dSite.Click += (s, e) => Stores.Open("https://discord.com/developers/applications");
        var dl = new Grid();
        dl.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) }); dl.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        extraStops.Add(dSite); Grid.SetColumn(dSite, 1); dl.Children.Add(discordBox); dl.Children.Add(dSite);
        rows.Children.Add(dl);

        rows = SetSection("Library", "\uE8F1", "Which games show up in the launcher.");
        rows.Children.Add(new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), Margin = new Thickness(0, 0, 0, 6),
            Text = "Turn a game off to hide it from the library. Nothing is uninstalled: turn it back on any time." });
        // find games: a search (typed, or with the controller's keyboard) and a pill per store
        var find = new Grid { Margin = new Thickness(0, 4, 0, 8) };
        find.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) }); find.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        libSearch = new TextBox { Height = 36, FontSize = 13, Padding = new Thickness(10, 0, 10, 0), VerticalContentAlignment = VerticalAlignment.Center,
            Background = Ui.Brush("#0A0E11"), Foreground = Ui.Brush(Ui.Text), BorderBrush = Ui.Brush("#26333C"), CaretBrush = Ui.Brush(Ui.Text) };
        libSearch.TextChanged += (s, e) => FilterLibrary();
        var typeBtn = MakeButton("Type", 36); typeBtn.Margin = new Thickness(8, 0, 0, 0);
        typeBtn.Click += (s, e) => OpenOsk("Find a game", libSearch.Text, t => libSearch.Text = t, t => libSearch.Text = t ?? "", null);
        Grid.SetColumn(typeBtn, 1); find.Children.Add(libSearch); find.Children.Add(typeBtn); extraStops.Add(typeBtn);
        rows.Children.Add(find);
        libStores = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 6) };
        foreach (var st in new[] { new[] { "all", "All" }, new[] { "recomp", "Recomps" }, new[] { "steam", "Steam" }, new[] { "epic", "Epic Games" }, new[] { "gog", "GOG" } }) {
            if (st[0] != "all" && st[0] != "recomp" && !Games.Any(g => StoreOf(g) == st[0])) continue;
            var b = MakeButton(st[1], 32); b.FontSize = 12.5; b.Margin = new Thickness(0, 0, 8, 0); b.Tag = st[0];
            b.Click += (s, e) => { libStore = (string)((Button)s).Tag; FilterLibrary(); };
            libStores.Children.Add(b);
        }
        rows.Children.Add(libStores);
        // these act on the games shown (after the search and store)
        showButtons = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 4) };
        foreach (var sb in new[] { new[] { "Show these", "on" }, new[] { "Hide these", "off" }, new[] { "Only installed", "installed" } }) {
            var b = MakeButton(sb[0], 32); b.FontSize = 12.5; b.Margin = new Thickness(0, 0, 8, 0); string mode = sb[1];
            b.Click += (s, e) => { foreach (var g in LibGames()) if (showToggles[g.Id].Root.Visibility == Visibility.Visible) SetToggle(showToggles[g.Id], mode == "on" || (mode == "installed" && g.Inst != null), false); };
            showButtons.Children.Add(b);
        }
        libCount = new TextBlock { FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(6, 0, 0, 0) };
        showButtons.Children.Add(libCount);
        rows.Children.Add(showButtons);
        showGrid = new UniformGrid { Columns = 2 };
        foreach (var g in Games.Where(x => !IsFolder(x) && !IsFolderBack(x)).OrderBy(Catalog.SeriesOf).ThenBy(x => x.Rank)) {
            var t = NewToggle(g.Name, null); t.Root.Margin = new Thickness(0, 4, 18, 4);
            showToggles[g.Id] = t; showGrid.Children.Add(t.Root);
        }
        rows.Children.Add(showGrid);
        FilterLibrary();

        rows = SetSection("Game folders", "\uE8B7", "Where each game is (or will be) installed.");
        var defs = new List<FolderRow>();
        foreach (var g in Games.OrderBy(Catalog.SeriesOf).ThenBy(x => x.Rank)) {
            if (g.ByStore || g.App != null) continue;   // the store decides where its games go; the launcher's pages have none
            defs.Add(new FolderRow { G = g, Key = g.SettingsKey, Label = g.SettingsLabel, File = g.CheckFile, New = true });
            if (g.Id == "totk") defs.Add(new FolderRow { Key = "TotkUpdaterDir", Label = "TotK Updater (installs TotK updates)", File = "update-worker.ps1", New = false });
        }
        foreach (var r in defs) {
            var row = new StackPanel { Margin = new Thickness(0, 8, 0, 0) };
            var head = new Grid();
            head.Children.Add(new TextBlock { Text = r.Label, FontSize = 13, FontFamily = Ui.Semi });
            r.Check = new TextBlock { FontSize = 11.5, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom };
            head.Children.Add(r.Check);
            var line = new Grid { Margin = new Thickness(0, 6, 0, 0) };
            line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) }); line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            r.Box = new TextBox { Style = (Style)W.FindResource("PathBox"), Height = 38 };
            r.Btn = MakeButton("Browse"); Grid.SetColumn(r.Btn, 1);
            var rr = r;
            r.Btn.Click += (s, e) => { if (padUsed) OpenFbFolder(rr); else BrowseInto(rr.Box, rr.Label + " folder (the one with " + rr.File + ")"); };
            r.Box.TextChanged += (s, e) => CheckPathLabel(rr);
            line.Children.Add(r.Box); line.Children.Add(r.Btn);
            row.Children.Add(head); row.Children.Add(line);
            rows.Children.Add(row);
            folderRows.Add(r);
        }
        N<Button>("BtnSetClose").Click += (s, e) => CloseSettings();
        N<Button>("BtnSetCancel").Click += (s, e) => CloseSettings();
        N<Rectangle>("SettingsDim").MouseLeftButtonDown += (s, e) => CloseSettings();
        N<Button>("BtnSetSave").Click += (s, e) => SaveSettingsPanel();
        N<Button>("BtnSetDefaults").Click += (s, e) => {
            if (setSections[setSection].Name == "Controller") {
                foreach (var c in setChoices.Where(c => c.Key.StartsWith("Pad"))) PickChoice(c, c.Values[c.Def]);
                SetToggle(optRumble, true, false); PreviewPadStyle();
            } else foreach (var r in folderRows) r.Box.Text = Settings.Default(r.Key);
        };
    }
    // ---------- the interface sounds: on or off, and a volume meter like the music's (HomeMusic.cs) ----------
    // SoundVolume is what plays (0 when they're off); SoundLevel keeps the meter's level while they're off
    Toggle optSounds; readonly List<Button> soundBars = new List<Button>(); TextBlock soundVolText; int pickedVolume = 50;
    void SoundRows(StackPanel rows) {
        optSounds = NewToggle("Sounds", "Little clicks and chimes as you move around and start games.");
        rows.Children.Add(optSounds.Root); extraStops.Add(optSounds.Root);
        rows.Children.Add(MeterRow("Sounds volume", soundBars, out soundVolText, v => { PickVolume(v); Sound.Play(Sfx.Select, pickedVolume); }));
    }
    void PickVolume(int v) {
        pickedVolume = Math.Max(10, Math.Min(100, (int)Math.Round(v / 10.0) * 10));
        PaintMeter(soundBars, soundVolText, pickedVolume);
    }
    // ---------- theme picker: a small preview of each theme in its own colours ----------
    UniformGrid themeGrid; string pickedTheme;
    Button ThemeSwatch(ThemeDef th) {
        Func<string, SolidColorBrush> raw = h => { var b = new SolidColorBrush(Theme.Parse(h.TrimStart('#'))); b.Freeze(); return b; };
        Color bg = Theme.Parse(th.Bg.TrimStart('#')), ink = Theme.Parse(th.Ink.TrimStart('#'));
        var face = new Grid { Height = 74, ClipToBounds = true };
        face.Children.Add(new Border { CornerRadius = new CornerRadius(10),
            Background = new LinearGradientBrush(Theme.Mix(bg, Theme.Parse(th.Accent.TrimStart('#')), 0.28), bg, 35) });
        // a mini card and two buttons in the theme's accents
        var mini = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(12, 0, 0, 12), VerticalAlignment = VerticalAlignment.Bottom };
        mini.Children.Add(new Border { Width = 26, Height = 26, CornerRadius = new CornerRadius(7), Background = new LinearGradientBrush(Theme.Parse(th.Accent.TrimStart('#')), Theme.Parse(th.Accent2.TrimStart('#')), 45) });
        mini.Children.Add(new Border { Width = 40, Height = 12, CornerRadius = new CornerRadius(6), Margin = new Thickness(10, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center, Background = raw(th.Ink) });
        mini.Children.Add(new Border { Width = 22, Height = 12, CornerRadius = new CornerRadius(6), Margin = new Thickness(6, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center, Background = raw(th.Accent2) });
        face.Children.Add(mini);
        face.Children.Add(new TextBlock { Text = th.Name, FontSize = 13, FontFamily = Ui.Semi, Foreground = new SolidColorBrush(ink), Margin = new Thickness(12, 9, 0, 0) });
        var card = new Border { CornerRadius = new CornerRadius(12), BorderThickness = new Thickness(2), Padding = new Thickness(2), Child = face, BorderBrush = Brushes.Transparent };
        var b2 = new Button { Content = card, Margin = new Thickness(0, 0, 10, 10), Cursor = Cursors.Hand, ToolTip = th.Desc, Tag = th.Id, Focusable = false };
        b2.Template = (ControlTemplate)XamlReader.Parse("<ControlTemplate xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" TargetType=\"Button\"><ContentPresenter/></ControlTemplate>");
        b2.Click += (s, e) => PickTheme(th.Id);
        return b2;
    }
    void PickTheme(string id) {
        pickedTheme = id;
        foreach (Button b in themeGrid.Children) {
            bool on = (string)b.Tag == id;
            ((Border)b.Content).BorderBrush = on ? Ui.Brush(Ui.Text) : Brushes.Transparent;
        }
    }
    void CheckPathLabel(FolderRow r) {
        string dir = Paths.Expand(r.Box.Text.Trim());
        var l = r.Check;
        if (dir.Length == 0) { l.Text = "Enter a folder"; l.Foreground = Ui.Brush(Ui.Red); return; }
        bool found = r.File.IndexOfAny(new[] { '*', '?' }) >= 0 ? Directory.Exists(dir) && Directory.GetFiles(dir, r.File).Length > 0 : File.Exists(Path.Combine(dir, r.File));
        if (found) { l.Text = "\u2713  " + r.File + " found"; l.Foreground = Ui.Brush(Ui.Teal); }
        else if (r.New) { l.Text = "Not installed here yet: Install puts it here"; l.Foreground = Ui.Brush(Ui.Muted); }
        else if (Directory.Exists(dir)) { l.Text = r.File + " isn't in this folder"; l.Foreground = Ui.Brush(Ui.Gold); }
        else { l.Text = "This folder doesn't exist"; l.Foreground = Ui.Brush(Ui.Red); }
    }
    void OpenSettings(string section = null) {
        GlowSettings();   // Glow's look, once (GlowPanels.cs)
        foreach (var r in folderRows) { r.Box.Text = Settings.Get(r.Key); CheckPathLabel(r); }
        foreach (var c in setChoices) PickChoice(c, c.Key == "OnPlay" ? OnPlayMode() : Settings.Get(c.Key).Length > 0 ? Settings.Get(c.Key) : c.Values[c.Def]);
        SetToggle(optRumble, Settings.On("PadRumble"), true);
        SetToggle(optFull, Settings.Get("Fullscreen") == "True", true);
        SetToggle(optStartup, StartsWithWindows(), true);
        SetToggle(optAuto, Settings.On("AutoCheck"), true);
        { int lv; SetToggle(optSounds, Sound.Volume > 0, true); PickVolume(Sound.Volume > 0 ? Sound.Volume : int.TryParse(Settings.Get("SoundLevel"), out lv) ? lv : 50); }
        SetToggle(optMusic, MusicOnSaved, true); PickMusicVolume(MusicVolumeSaved);
        tokenBox.Password = Settings.Get("GitHubToken");
        steamKeyBox.Password = Settings.Get("SteamApiKey");
        friendsCodeText.Text = FriendsNet.MyCode != null ? "Your friend code: " + FriendsNet.MyCode : "Your friend code is made the first time you open Friends.";
        discordBox.Text = Settings.Get("DiscordAppId");
        weatherBox.Text = Settings.Get("WeatherCity");
        FillRemoteInfo();
        tokenCheck.Text = tokenBox.Password.Length > 0 ? "A token is saved." : ""; tokenCheck.Foreground = Ui.Brush(Ui.Muted);
        foreach (var g in LibGames()) SetToggle(showToggles[g.Id], !g.Hidden, true);
        autoHideWas = Settings.Get("StoreAutoHide"); renderWas = Settings.Get("Render"); monitorWas = Settings.Get("Monitor"); storesWas = Settings.Get("SteamLibrary") + "|" + Settings.Get("OtherStores") + "|" + Settings.Get("TvApp");
        pickedTheme = Theme.Current.Id; PickStyle(Theme.Style);
        fb.Visibility = Visibility.Collapsed;
        ShowCard("SettingsLayer", "SettingsCard");
        ShowSetSection(section != null ? Math.Max(0, setSections.FindIndex(x => x.Name == section)) : 0);
        ((RotateTransform)N<TextBlock>("GearIcon").RenderTransform).BeginAnimation(RotateTransform.AngleProperty, Anim(90, 500, 0));
    }
    void CloseSettings() {
        HideCard("SettingsLayer", "SettingsCard");
        SetPadKind(padKind);   // the button names as saved (a preview may have changed them)
        ((RotateTransform)N<TextBlock>("GearIcon").RenderTransform).BeginAnimation(RotateTransform.AngleProperty, Anim(0, 500));
    }
    void BrowseInto(TextBox box, string title) {
        using (var d = new System.Windows.Forms.FolderBrowserDialog { Description = title }) {
            if (Directory.Exists(box.Text)) d.SelectedPath = box.Text;
            if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) box.Text = d.SelectedPath;
        }
    }
    void SaveSettingsPanel() {
        Sound.Play(Sfx.Select, optSounds.On ? pickedVolume : 0);
        foreach (var r in folderRows) Settings.Set(r.Key, r.Box.Text.Trim().TrimEnd('\\'));
        foreach (var c in setChoices) Settings.Set(c.Key, c.Picked);
        Settings.Set("PadRumble", optRumble.On ? "on" : "off");
        Settings.Set("AutoCheck", optAuto.On ? "on" : "off");
        Sound.Volume = optSounds.On ? pickedVolume : 0; Settings.Set("SoundVolume", Sound.Volume.ToString()); Settings.Set("SoundLevel", pickedVolume.ToString());
        Settings.Set("HomeMusicOn", optMusic.On ? "on" : "off"); Settings.Set("HomeMusicVolume", pickedMusicVolume.ToString());
        ApplyPadSettings();
        ApplyScale();
        Settings.Set("Fullscreen", optFull.On ? "True" : "");
        if (optFull.On != isFull) SetFullscreen(optFull.On);
        Settings.Set("GitHubToken", tokenBox.Password.Trim());
        bool newTown = Settings.Get("WeatherCity") != weatherBox.Text.Trim();
        Settings.Set("WeatherCity", weatherBox.Text.Trim());
        W.Dispatcher.BeginInvoke(new Action(() => FetchWeather()));   // with the unit saved below too
        Settings.Set("DiscordAppId", new string(discordBox.Text.Where(char.IsDigit).ToArray()));
        W.Dispatcher.BeginInvoke(new Action(ApplyRemote));   // after the choices below are saved too
        if (Settings.Get("SteamApiKey") != steamKeyBox.Password.Trim()) { Settings.Set("SteamApiKey", steamKeyBox.Password.Trim()); }
        try {
            if (optStartup.On != StartsWithWindows() || (optStartup.On && File.Exists(StartupLink))) SetStartsWithWindows(optStartup.On);   // SystemPage.cs
        } catch (Exception e) { Log("Couldn't change the Startup folder: " + e.Message, Ui.Red); }
        if (autoHideWas != Settings.Get("StoreAutoHide")) LoadHidden();   // switched: the store games all hide, or all show
        else { foreach (var g in LibGames()) g.Hidden = !showToggles[g.Id].On; SaveHidden(); }
        bool newTheme = (pickedTheme != null && pickedTheme != Theme.Current.Id) || (pickedStyle != null && pickedStyle != Theme.Style);
        if (newTheme) { Settings.Set("Theme", pickedTheme); if (pickedStyle != null) Settings.Set("LauncherStyle", pickedStyle); }
        Settings.Save();
        // a new theme: the launcher opens again in it (the window is built in its colours); the same when the stores
        // whose games it lists changed (the library is read as it opens)
        if (newTheme || renderWas != Settings.Get("Render") || storesWas != Settings.Get("SteamLibrary") + "|" + Settings.Get("OtherStores") + "|" + Settings.Get("TvApp")) {
            Settings.Set("LastGame", sel.Id); Settings.Save();
            try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(System.Reflection.Assembly.GetExecutingAssembly().Location, "-Restart -Select " + sel.Id + (isFull ? " -Full" : "")) { WorkingDirectory = Paths.Root }); } catch { }
            W.Close();
            return;
        }
        SetAutoCheck();
        ApplySettings();
        homeFolder = null; ApplySort(true); ApplyFilter();   // Home in folders, or not
        if (monitorWas != Settings.Get("Monitor")) MoveToMonitor();
        ApplyScale();
        foreach (var g in Games) { Icons.Load(g); ApplyIcon(g); }
        CloseSettings();
        ShowGame(sel);
        CheckAll(false);
    }
    void TestToken() {
        string tok = tokenBox.Password.Trim();
        if (tok.Length == 0) { tokenCheck.Text = ""; return; }
        tokenCheck.Text = "Checking the token..."; tokenCheck.Foreground = Ui.Brush(Ui.Muted);
        System.Threading.Tasks.Task.Factory.StartNew(() => { try { return Engine.TokenLimit(tok); } catch { return null; } })
            .ContinueWith(t => W.Dispatcher.BeginInvoke(new Action(() => {
                var parts = t.Result != null ? t.Result.Split('|') : null;
                if (parts != null && double.Parse(parts[0]) > 60) {
                    tokenCheck.Text = string.Format("\u2713  The token works: {0:N0} checks an hour ({1:N0} left).", double.Parse(parts[0]), double.Parse(parts[1]));
                    tokenCheck.Foreground = Ui.Brush(Ui.Teal);
                } else { tokenCheck.Text = "GitHub didn't accept this token: check that it was copied whole, or make a new one."; tokenCheck.Foreground = Ui.Brush(Ui.Red); }
            })));
    }
    // controller in Settings: a list of stops (switches, buttons, the folders' Browse buttons)
    List<FrameworkElement> setStops = new List<FrameworkElement>();
    int setIdx = -1;
    // the stops of the section shown, then the buttons at the bottom
    List<FrameworkElement> SetStops() {
        var all = new List<FrameworkElement>();
        if (padDiagramBox != null) all.Add(padDiagramBox);
        foreach (FrameworkElement b in styleGrid.Children) all.Add(b);
        foreach (FrameworkElement b in themeGrid.Children) all.Add(b);
        foreach (var c in setChoices) all.AddRange(c.Buttons);
        foreach (var t in new[] { optFull, optStartup, optAuto }) all.Add(t.Root);
        all.Add(optRumble.Root);
        all.Add(tokenSite);
        all.AddRange(extraStops);
        foreach (FrameworkElement b in libStores.Children) all.Add(b);
        foreach (FrameworkElement b in showButtons.Children) if (b is Button) all.Add(b);
        foreach (FrameworkElement c in showGrid.Children) if (c.Visibility == Visibility.Visible) all.Add(c);
        foreach (var r in folderRows) { all.Add(r.Box); all.Add(r.Btn); }
        // the boxes to type in: A opens the on-screen keyboard (Controller.cs)
        foreach (Control box in new Control[] { tokenBox, steamKeyBox, discordBox, weatherBox, libSearch }) if (box != null) all.Add(box);
        var panel = setSections[setSection].Panel;
        var s = all.Where(el => el.IsDescendantOf(panel)).ToList();
        var def = N<Button>("BtnSetDefaults");
        if (def.Visibility == Visibility.Visible) s.Add(def);
        s.Add(N<Button>("BtnSetCancel")); s.Add(N<Button>("BtnSetSave"));
        return s;
    }
    Button tokenSite; TextBlock friendsCodeText, friendsStatus; Border padDiagramBox;
    // a box in Settings typed with the controller: the on-screen keyboard, titled with the line above the box
    void SettingsType(FrameworkElement el) {
        var pb = el as PasswordBox; var tb = el as TextBox;
        string title = pb == steamKeyBox ? "Steam Web API key" : pb == tokenBox ? "GitHub token" : tb == discordBox ? "Discord application ID" : tb == weatherBox ? "Your town (for the weather)"
            : tb == libSearch ? "Find a game" : "Folder";
        string start = pb != null ? pb.Password : tb.Text;
        OpenOsk(title, start, null, text => { if (pb != null) pb.Password = text ?? ""; else tb.Text = text ?? ""; }, null, pb != null);
    }

    // ---------- the sections (LB / RB on a controller) ----------
    class SetSec { public string Name, Desc; public StackPanel Panel; public Border Tab; }
    readonly List<SetSec> setSections = new List<SetSec>();
    int setSection;
    StackPanel SetSection(string name, string glyph, string desc) {
        var panel = new StackPanel { Visibility = Visibility.Collapsed };
        N<StackPanel>("SetRows").Children.Add(panel);
        var row = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        row.Children.Add(new TextBlock { Text = glyph, FontFamily = Ui.Mdl, FontSize = 17, Width = 24, VerticalAlignment = VerticalAlignment.Center });
        row.Children.Add(new TextBlock { Text = name, FontSize = 15, FontFamily = Ui.Semi, Margin = new Thickness(12, 0, 0, 1), VerticalAlignment = VerticalAlignment.Center });
        var tab = new Border { Height = 48, CornerRadius = new CornerRadius(12), Padding = new Thickness(14, 0, 10, 0), Margin = new Thickness(0, 0, 0, 4), Child = row, Cursor = Cursors.Hand, Background = Ui.Brush("#00000000") };
        int idx = setSections.Count;
        tab.MouseLeftButtonUp += (s, e) => { Sound.Play(Sfx.Move); ShowSetSection(idx); };
        N<StackPanel>("SetTabs").Children.Add(tab);
        setSections.Add(new SetSec { Name = name, Desc = desc, Panel = panel, Tab = tab });
        return panel;
    }
    void ShowSetSection(int i) {
        int n = setSections.Count;
        setSection = ((i % n) + n) % n;
        for (int k = 0; k < n; k++) {
            var sec = setSections[k]; bool on = k == setSection;
            sec.Panel.Visibility = on ? Visibility.Visible : Visibility.Collapsed;
            sec.Tab.Background = on ? Ui.Brush(Ui.Teal) : Ui.Brush("#00000000");
            foreach (var t in ((StackPanel)sec.Tab.Child).Children.OfType<TextBlock>()) t.Foreground = on ? Ui.Brush(Theme.Current.Light ? "#ffffff" : "#0A0E11") : Ui.Brush(Ui.Text);
        }
        var cur = setSections[setSection];
        N<TextBlock>("SetSectionTitle").Text = cur.Name;
        N<TextBlock>("SetSectionDesc").Text = cur.Desc;
        var def = N<Button>("BtnSetDefaults");
        def.Visibility = cur.Name == "Controller" || cur.Name == "Game folders" ? Visibility.Visible : Visibility.Collapsed;
        def.Content = cur.Name == "Controller" ? "Reset controller settings" : "Reset folders";
        N<ScrollViewer>("SetScroll").ScrollToTop();
        cur.Panel.BeginAnimation(UIElement.OpacityProperty, Anim(1, 220, 0));
        cur.Tab.BringIntoView();
        GlowSetTabs();   // Glow's look (GlowPanels.cs)
        if (padDiagram != null) padDiagram.Show(0);
        // the layout is needed to know which stops are in the section
        W.Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() => {
            setStops = SetStops(); setIdx = -1; MarkSetStop(-1);
            if (padUsed && setStops.Count > 0) { setIdx = 0; MarkSetStop(0); }
            SetHints();
        }));
    }
    // the nearest stop in a direction (up, down, left, right), or -1
    static int Nearest(List<FrameworkElement> stops, int from, int dx, int dy, Visual root) {
        if (from < 0 || from >= stops.Count || !stops[from].IsVisible) return -1;
        Func<FrameworkElement, Point> centre = el => el.TransformToAncestor(root).Transform(new Point(el.ActualWidth / 2, el.ActualHeight / 2));
        var c0 = centre(stops[from]);
        int best = -1; double bestScore = double.MaxValue;
        for (int i = 0; i < stops.Count; i++) {
            if (i == from || !stops[i].IsVisible) continue;
            var c = centre(stops[i]);
            double along = (c.X - c0.X) * dx + (c.Y - c0.Y) * dy, across = Math.Abs((c.X - c0.X) * dy) + Math.Abs((c.Y - c0.Y) * dx);
            if (along < 6) continue;
            double score = along + across * (dy != 0 ? 0.4 : 3);
            if (score < bestScore) { bestScore = score; best = i; }
        }
        return best;
    }
    // what the launcher does when a game starts: stay open, close, or wait in the tray (older settings: CloseOnPlay)
    string OnPlayMode() {
        string v = Settings.Get("OnPlay");
        if (v == "stay" || v == "close" || v == "tray") return v;
        return Settings.Get("CloseOnPlay") == "off" ? "stay" : "close";
    }

    // ---------- the Controller section ----------
    class SetChoice { public string Key, Picked; public string[] Values; public int Def; public Button[] Buttons; }
    readonly List<SetChoice> setChoices = new List<SetChoice>();
    Toggle optRumble;
    void BuildPadSection(StackPanel rows) {
        padStatus = new TextBlock { FontSize = 12.5, Foreground = Ui.Brush(Ui.Muted), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, 10) };
        rows.Children.Add(padStatus);
        // the controller, with what each button does in the launcher; buttons light up as they're pressed
        padDiagram = new ControllerView { Callouts = true, Height = 520, Margin = new Thickness(0, 0, 0, 6), Actions = new[] {
            new[] { "A", "Pick, start a game" }, new[] { "B", "Back" }, new[] { "X", "Update the game" }, new[] { "Y", "Game page" },
            new[] { "LB", "Profiles (Filter in All games)" }, new[] { "RB", "Favourite (Search in All games)" },
            new[] { "Move", "Move around" }, new[] { "LS", "Sort (press the stick)" }, new[] { "RS", "All games (press), scroll" },
            new[] { "\u2261", "Settings" }, new[] { "\u29C9", "Full screen" },
            new[] { "LT", "Letter back (All games)" }, new[] { "RT", "Letter on (All games)" }, new[] { "Home", "In-game menu" } } };
        var diagramBox = new Border { Background = Ui.Brush("#0D1215"), CornerRadius = new CornerRadius(16), Padding = new Thickness(10, 14, 10, 14), Child = padDiagram, Margin = new Thickness(0, 0, 0, 14) };
        rows.Children.Add(diagramBox); padDiagramBox = diagramBox;   // the first stop: the section opens on it, at the top
        rows.Children.Add(BuildPadTest());   // sticks, triggers, every button, buzz (PadTest.cs)
        rows.Children.Add(ChoiceRow("PadPrompts", "Button names", "The names and colours in the hints. Automatic follows the controller plugged in.", 0,
            new[] { "auto", "xbox", "playstation", "nintendo" }, new[] { "Automatic", "Xbox", "PlayStation", "Nintendo" }));
        rows.Children.Add(ChoiceRow("PadConfirm", "Pick with", "Automatic: the right button on Switch controllers (as on a Switch), the bottom button on others.", 0,
            new[] { "auto", "bottom", "right" }, new[] { "Automatic", "Bottom button", "Right button" }));
        rows.Children.Add(ChoiceRow("PadRepeat", "Moving when held", "How fast the selection keeps moving while a direction is held.", 1,
            new[] { "slow", "normal", "fast" }, new[] { "Slow", "Normal", "Fast" }));
        rows.Children.Add(ChoiceRow("PadStick", "Stick sensitivity", "High moves with a small push; Low ignores a worn stick that drifts.", 1,
            new[] { "low", "normal", "high" }, new[] { "Low", "Normal", "High" }));
        rows.Children.Add(ChoiceRow("PadMenu", "In-game menu", "The Xbox, PS or Home button (or View and Menu together) opens a menu over the game: resume, go to the launcher, or close the game. Needs the launcher to stay open or wait in the tray.", 0,
            new[] { "on", "off" }, new[] { "On", "Off" }));
        rows.Children.Add(ChoiceRow("PadScummVm", "ScummVM games", "Putt-Putt, Freddi Fish, Pajama Sam, Spy Fox and other games that run in ScummVM: the launcher turns on their controller support each time they start. The left stick moves the pointer, A clicks, B right-clicks.", 0,
            new[] { "on", "off" }, new[] { "On", "Off" }));
        optRumble = NewToggle("Vibration", "A short buzz when a game starts (Xbox controllers, and others through Steam Input).");
        rows.Children.Add(optRumble.Root);
        var pair = MakeButton("Pair a controller", 38); pair.HorizontalAlignment = HorizontalAlignment.Left; pair.Margin = new Thickness(0, 10, 0, 0);
        pair.Click += (s, e) => OpenBluetooth();   // Bluetooth.cs
        rows.Children.Add(pair); extraStops.Add(pair);
        rows.Children.Add(new TextBlock { FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 12, 0, 0),
            Text = "PlayStation (DualShock 4, DualSense) and Switch Pro controllers work without Steam: plug them in or pair them by Bluetooth. When Steam Input, DS4Windows or BetterJoy is running, the launcher uses that instead." });
    }
    FrameworkElement ChoiceRow(string key, string label, string desc, int def, string[] values, string[] names) {
        var c = new SetChoice { Key = key, Values = values, Def = def, Picked = values[def], Buttons = new Button[values.Length] };
        var row = new Grid { Margin = new Thickness(0, 8, 0, 8) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 16, 0) };
        text.Children.Add(new TextBlock { Text = label, FontSize = 13, FontFamily = Ui.Semi });
        text.Children.Add(new TextBlock { Text = desc, FontSize = 11.5, Foreground = Ui.Brush(Ui.Muted), TextWrapping = TextWrapping.Wrap });
        var bar = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        for (int i = 0; i < values.Length; i++) {
            var b = MakeButton(names[i], 32); b.FontSize = 12; b.Padding = new Thickness(12, 0, 12, 0); b.Margin = new Thickness(6, 0, 0, 0);
            string v = values[i];
            b.Click += (s, e) => { PickChoice(c, v); Sound.Play(Sfx.Select); if (key == "PadPrompts" || key == "PadConfirm") PreviewPadStyle(); };
            c.Buttons[i] = b; bar.Children.Add(b);
        }
        Grid.SetColumn(bar, 1);
        row.Children.Add(text); row.Children.Add(bar);
        setChoices.Add(c);
        return row;
    }
    void PickChoice(SetChoice c, string v) {
        if (Array.IndexOf(c.Values, v) < 0) v = c.Values[c.Def];
        c.Picked = v;
        for (int i = 0; i < c.Values.Length; i++) {
            var b = c.Buttons[i]; bool on = c.Values[i] == v;
            if (on) { b.Background = Ui.Brush(Ui.Teal); b.Foreground = Ui.Brush(Theme.Current.Light ? "#ffffff" : "#0A0E11"); }
            else { b.ClearValue(Control.BackgroundProperty); b.ClearValue(Control.ForegroundProperty); }
        }
    }
    // the button names as picked, before saving: shown on the drawing and in the hints
    void PreviewPadStyle() {
        string prompts = setChoices.First(c => c.Key == "PadPrompts").Picked, confirm = setChoices.First(c => c.Key == "PadConfirm").Picked;
        PadStyle.Kind = prompts == "xbox" ? PadKind.Xbox : prompts == "playstation" ? PadKind.PlayStation : prompts == "nintendo" ? PadKind.Switch : (padKind != PadKind.None ? padKind : PadKind.Xbox);
        PadStyle.ConfirmRight = confirm == "right" || (confirm != "bottom" && padKind == PadKind.Switch);
        padDiagram.Kind = PadStyle.Kind; padDiagram.InvalidateVisual();
        hintsShown = null; SetHints();
    }
    static readonly DropShadowEffect SetGlow = new DropShadowEffect { Color = Ui.Col("#3FB8A0"), BlurRadius = 18, ShadowDepth = 0, Opacity = 1 };
    void MarkSetStop(int i) {
        for (int k = 0; k < setStops.Count; k++) {
            var el = setStops[k]; bool on = k == i;
            if (el.Tag is Toggle) ((Grid)el).Background = Ui.Brush(on ? "#203039" : "#00000000");
            else el.Effect = on ? SetGlow : null;
        }
    }
    void SelectSetStop(int i) {
        if (setStops.Count == 0) return;
        int was = setIdx;
        setIdx = Math.Max(0, Math.Min(setStops.Count - 1, i));
        if (was >= 0) Sound.Play(setIdx != was ? Sfx.Move : Sfx.Bump);
        MarkSetStop(setIdx);
        setStops[setIdx].BringIntoView();
    }

    // ---------- uninstall ----------
    Toggle keepSaves; Game uninstGame;
    void BuildUninstall() {
        keepSaves = NewToggle("Keep a backup of my saves and settings", "");
        N<StackPanel>("UninstToggleHost").Children.Add(keepSaves.Root);
        N<Button>("BtnUninstCancel").Click += (s, e) => CloseUninstall();
        N<Rectangle>("UninstDim").MouseLeftButtonDown += (s, e) => CloseUninstall();
        N<Button>("BtnUninstGo").Click += (s, e) => TryAction("Uninstalling " + uninstGame.Name, ConfirmUninstall);
    }
    void OpenUninstall(Game g) {
        if (g.ByStore) { StoreUninstall(g); return; }
        uninstGame = g;
        N<Image>("UninstIcon").Source = (ImageSource)g.Icon;
        N<TextBlock>("UninstTitle").Text = "Uninstall " + g.Name + "?";
        N<TextBlock>("UninstPath").Text = g.Dir;
        var size = N<TextBlock>("UninstSize"); size.Text = "Working out the size...";
        bool saves = !string.IsNullOrEmpty(g.Saves);
        keepSaves.Root.Visibility = saves ? Visibility.Visible : Visibility.Collapsed;
        SetToggle(keepSaves, saves, true);
        N<TextBlock>("UninstNote").Text = saves
            ? "Kept: " + string.Join(", ", g.Saves.Split(';').Select(p => Path.GetFileName(p.TrimEnd('\\')))) + ", copied to " + g.Backups + " (the Backups button opens it). Play time is kept too."
            : g.Id == "mkwii" ? "This removes Wheel Wizard. Its data and the Mario Kart Wii it built are kept elsewhere (Wheel Wizard manages them): uninstall those in Wheel Wizard first if you want them gone."
            : "Play time is kept.";
        string warn = g.Dir.IndexOf(@"\Quiver\", StringComparison.OrdinalIgnoreCase) >= 0 ? "This folder belongs to Quiver: Quiver will see the game as missing."
                    : g.Id == "totk" ? "The TotK Updater and its backups stay; only the game folder goes."
                    : g.Id == "longshot" ? "Its builds in LongshotLauncher-data go with it. Your saves in " + Paths.Expand(@"%APPDATA%\Longshot") + " stay." : "";
        var w = N<TextBlock>("UninstWarn"); w.Text = warn; w.Visibility = warn.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        N<Button>("BtnUninstGo").IsEnabled = true;
        string dir = g.Dir;
        System.Threading.Tasks.Task.Factory.StartNew(() => {
            long bytes = 0; int files = 0;
            try { foreach (var f in new DirectoryInfo(dir).EnumerateFiles("*", SearchOption.AllDirectories)) { bytes += f.Length; files++; } } catch { }
            return Tuple.Create(bytes, files);
        }).ContinueWith(t => W.Dispatcher.BeginInvoke(new Action(() => {
            if (uninstGame != null && uninstGame.Dir == dir) size.Text = string.Format("{0:N1} GB in {1:N0} files", t.Result.Item1 / 1073741824.0, t.Result.Item2);
        })));
        ShowCard("UninstLayer", "UninstCard");
    }
    void CloseUninstall() { HideCard("UninstLayer", "UninstCard"); }
    void ConfirmUninstall() {
        var g = uninstGame; if (g == null) return;
        if (Engine.RunsFrom(g.Dir)) { MessageBox.Show(W, "Close " + g.Name + " first: it's still running.", Brand.Name, MessageBoxButton.OK, MessageBoxImage.Information); return; }
        CloseUninstall();
        RunJobs(new List<Job> { new Job { G = g, Kind = "uninstall", KeepSaves = keepSaves.On && !string.IsNullOrEmpty(g.Saves) } });
    }

    // ---------- choose your game (before a first install) ----------
    Game romGame; string romBetter;
    void BuildRomPicker() {
        N<Button>("BtnRomFile").Click += (s, e) => PickRomFile();
        N<Button>("BtnRomFolder").Click += (s, e) => PickRomFolder();
        N<TextBox>("RomPath").TextChanged += (s, e) => CheckRomPath();
        N<Button>("BtnRomInstall").Click += (s, e) => TryAction("Installing " + romGame.Name, () => ConfirmRom(false));
        N<Button>("BtnRomSkip").Click += (s, e) => TryAction("Installing " + romGame.Name, () => ConfirmRom(true));
        N<Button>("BtnRomCancel").Click += (s, e) => CloseRomPicker();
        N<Button>("BtnRomClose").Click += (s, e) => CloseRomPicker();
        N<Rectangle>("RomDim").MouseLeftButtonDown += (s, e) => CloseRomPicker();
        N<Button>("BtnNspToggle").Click += (s, e) => {
            bool open = N<Border>("NspPanel").Visibility != Visibility.Visible;
            ShowNspPanel(open);
            if (open) W.Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() => N<Border>("NspPanel").BringIntoView()));
        };
        N<Button>("BtnNspBase").Click += (s, e) => PickInto(N<TextBox>("NspBase"), "Choose the " + romGame.Name + " base game NSP", "Switch package (*.nsp)|*.nsp");
        N<Button>("BtnNspUpdate").Click += (s, e) => PickInto(N<TextBox>("NspUpdate"), "Choose the " + romGame.Name + " update NSP", "Switch package (*.nsp)|*.nsp");
        N<Button>("BtnNspKeys").Click += (s, e) => PickInto(N<TextBox>("NspKeys"), "Choose prod.keys (dumped from your Switch)", "Switch keys (prod.keys)|prod.keys;*.keys");
        N<Button>("BtnNspOut").Click += (s, e) => {
            using (var d = new System.Windows.Forms.FolderBrowserDialog { Description = "Where to save the exefs and romfs folders" })
                if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) N<TextBox>("NspOut").Text = Path.Combine(d.SelectedPath, romGame.Id);
        };
        foreach (var n in new[] { "NspBase", "NspUpdate", "NspKeys", "NspOut" }) N<TextBox>(n).TextChanged += (s, e) => CheckNsp();
        N<Button>("BtnNspConvert").Click += (s, e) => TryAction("Converting the " + romGame.Name + " NSP", StartConvert);
    }
    void OpenRomPicker(Game g) {
        var spec = g.Rom; romGame = g;
        N<TextBlock>("RomGame").Text = g.Name.ToUpper() + "  \u2022  " + (g.Latest != null ? g.Latest.Tag : ""); N<TextBlock>("RomGame").Foreground = Ui.Brush(g.Accent);
        N<Image>("RomIcon").Source = (ImageSource)g.Icon;
        N<TextBlock>("RomTitle").Text = spec.Kind == "none" ? "Before you install" : "Choose your game";
        N<TextBlock>("RomNeeds").Text = g.Needs;
        var fm = N<WrapPanel>("RomFormats"); fm.Children.Clear();
        foreach (var f in spec.Formats) {
            fm.Children.Add(new Border { CornerRadius = new CornerRadius(8), Padding = new Thickness(10, 4, 10, 5), Margin = new Thickness(0, 0, 6, 6),
                Background = new SolidColorBrush(Ui.Alpha(g.Accent, 0x2E)), BorderBrush = new SolidColorBrush(Ui.Alpha(g.Accent, 0x80)), BorderThickness = new Thickness(1),
                Child = new TextBlock { Text = f.StartsWith(".") ? f.ToUpper() : f, FontSize = 12, FontFamily = Ui.Semi } });
        }
        bool pick = spec.Kind != "none";
        foreach (var n in new[] { "RomPickLabel", "RomPickRow", "RomCheck", "BtnRomSkip" }) ((FrameworkElement)W.FindName(n)).Visibility = pick ? Visibility.Visible : Visibility.Collapsed;
        N<Button>("BtnRomFile").Visibility = spec.Kind == "file" || spec.Kind == "both" ? Visibility.Visible : Visibility.Collapsed;
        N<Button>("BtnRomFolder").Visibility = spec.Kind == "folder" || spec.Kind == "both" ? Visibility.Visible : Visibility.Collapsed;
        string how = spec.Handoff == "tod" ? "Your disc then goes straight to its installer."
                   : spec.Handoff == "discs" ? "Choose Disc 1: Disc 2 is found next to it, so keep both images in one folder. Then the game is built on this PC from them (one to two hours, about 50 GB free)."
                   : g.Id == "longshot" ? "Then the Longshot Launcher opens: Build the game there with your own copy (about 60 GB free, 15 to 30 minutes). After that, Play starts the game straight away."
                   : g.Rebuild != null ? "Then Hookshot Builder opens: choose your game there and keep its own game folder (" + Paths.Expand(@"%USERPROFILE%\Games\Hookshot") + "); Play starts the game from there."
                   : spec.Kind == "none" ? "Then the game's own setup opens and asks for your game."
                   : "Then the game's setup opens: paste the path there with Ctrl+V (it's copied for you).";
        N<TextBlock>("RomWhere").Text = g.Id == "totk"
            ? "Install downloads the TotK setup and opens it: choose your files there, and " + g.Dir + " as the install folder (or change it in Settings)."
            : "Installs into " + g.Dir + " (change it in Settings). The download is checked against its SHA-256 first. " + how;
        N<TextBox>("RomPath").Text = Roms.Get(g.Id) ?? "";
        CheckRomPath();
        N<Button>("BtnNspToggle").Visibility = spec.HasNsp ? Visibility.Visible : Visibility.Collapsed;
        if (spec.HasNsp) {
            N<TextBlock>("NspHint").Text = spec.NspHint;
            N<StackPanel>("NspUpdateRow").Visibility = spec.NspUpdate ? Visibility.Visible : Visibility.Collapsed;
            N<TextBlock>("NspUpdateLabel").Text = "UPDATE (.NSP)" + (spec.NspUpdateId != null ? "  \u2022  [" + spec.NspUpdateId + "]" : "");
            if (N<TextBox>("NspKeys").Text.Length == 0) N<TextBox>("NspKeys").Text = FindKeys();
            N<TextBox>("NspOut").Text = Path.Combine(Paths.Root, "dumps", g.Id);
        }
        ShowNspPanel(false);
        fb.Visibility = Visibility.Collapsed;
        ShowCard("RomLayer", "RomCard");
    }
    void CloseRomPicker() { HideCard("RomLayer", "RomCard"); }
    void CheckRomPath() {
        var g = romGame; if (g == null) return;
        if (g.Rom.Kind == "none") { N<Button>("BtnRomInstall").IsEnabled = true; return; }
        var r = RomCheck.Test(g.Rom, N<TextBox>("RomPath").Text);
        N<TextBlock>("RomCheck").Text = r.Text; N<TextBlock>("RomCheck").Foreground = Ui.Brush(r.Color);
        N<Button>("BtnRomInstall").IsEnabled = r.Ok;
        romBetter = r.Better;
    }
    string StartDir(string cur) {
        cur = (cur ?? "").Trim('"');
        if (Directory.Exists(cur)) return cur;
        if (File.Exists(cur)) return Path.GetDirectoryName(cur);
        return null;
    }
    void PickRomFile() {
        if (padUsed) { OpenFb(); return; }
        using (var d = new System.Windows.Forms.OpenFileDialog { Title = "Choose your " + romGame.Name + " game file", Filter = (romGame.Rom.Filter ?? "Game files|*.*") + "|All files (*.*)|*.*" }) {
            var sd = StartDir(N<TextBox>("RomPath").Text); if (sd != null) d.InitialDirectory = sd;
            if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) N<TextBox>("RomPath").Text = d.FileName;
        }
    }
    void PickRomFolder() {
        if (padUsed) { OpenFb(); return; }
        using (var d = new System.Windows.Forms.FolderBrowserDialog { Description = "Choose the " + romGame.Name + " folder: " + string.Join(", ", romGame.Rom.Formats.Where(f => !f.StartsWith("."))) }) {
            var sd = StartDir(N<TextBox>("RomPath").Text); if (sd != null) d.SelectedPath = sd;
            if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) {
                N<TextBox>("RomPath").Text = d.SelectedPath;
                if (romBetter != null) N<TextBox>("RomPath").Text = romBetter;   // the game is one folder deeper
            }
        }
    }
    void PickInto(TextBox box, string title, string filter) {
        using (var d = new System.Windows.Forms.OpenFileDialog { Title = title, Filter = filter + "|All files (*.*)|*.*" }) {
            var sd = StartDir(box.Text); if (sd != null) d.InitialDirectory = sd;
            if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) box.Text = d.FileName;
        }
    }
    void ConfirmRom(bool skip) {
        var g = romGame; if (g == null) return;
        g.RomPath = null;
        if (!skip && g.Rom.Kind != "none") { g.RomPath = N<TextBox>("RomPath").Text.Trim().Trim('"'); Roms.Set(g.Id, g.RomPath); }
        CloseRomPicker();
        RunJobs(new List<Job> { new Job { G = g, Kind = g.Id == "totk" || g.Setup != null ? "setup" : "install" } });
    }

    // ---------- NSP to exefs + romfs ----------
    static string FindKeys() {
        string a = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), sys = Path.GetPathRoot(Environment.SystemDirectory);
        var c = new[] { Roms.Get("_keys"), Path.Combine(sys, @"Eden\prod.keys"), Path.Combine(a, @"eden\keys\prod.keys"), Path.Combine(a, @"yuzu\keys\prod.keys"),
            Path.Combine(a, @"suyu\keys\prod.keys"), Path.Combine(a, @"citron\keys\prod.keys"), Path.Combine(a, @"sudachi\keys\prod.keys"),
            Path.Combine(a, @"Ryujinx\system\prod.keys"), Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), @".switch\prod.keys") };
        return c.FirstOrDefault(p => !string.IsNullOrEmpty(p) && File.Exists(p)) ?? "";
    }
    static string TitleKeys(string keys) {
        if (string.IsNullOrEmpty(keys)) return "";
        string p = Path.Combine(Path.GetDirectoryName(keys), "title.keys");
        return File.Exists(p) ? p : "";
    }
    void ShowNspPanel(bool on) {
        N<Border>("NspPanel").Visibility = on ? Visibility.Visible : Visibility.Collapsed;
        N<TextBlock>("NspToggleIcon").Text = on ? "\uE70E" : "\uE70D";
        if (on) CheckNsp();
    }
    string T(string name) { return N<TextBox>(name).Text.Trim().Trim('"'); }
    void CheckNsp() {
        var g = romGame; if (g == null || !g.Rom.HasNsp) return;
        var s = g.Rom;
        string b = T("NspBase"), u = T("NspUpdate"), k = T("NspKeys"), o = T("NspOut");
        string bad = null, warn = null, why;
        if (b.Length == 0) bad = "Choose the base game NSP.";
        else if (!File.Exists(b)) bad = "The base game NSP doesn't exist.";
        else if (!b.EndsWith(".nsp", StringComparison.OrdinalIgnoreCase)) bad = "Only .nsp works here (not .nsz or .xci).";
        else if ((why = RomCheck.NspProblem(b)) != null) bad = "The base game file " + why;
        else if (s.NspUpdate && u.Length == 0) bad = "Choose the update NSP too.";
        else if (s.NspUpdate && !File.Exists(u)) bad = "The update NSP doesn't exist.";
        else if (s.NspUpdate && (why = RomCheck.NspProblem(u)) != null) bad = "The update file " + why;
        else if (k.Length == 0 || !File.Exists(k)) bad = "Choose your prod.keys.";
        else if (o.Length == 0) bad = "Choose where to save the exefs and romfs.";
        else if (o.Length > 80) bad = "That folder's path is too long for Windows (" + o.Length + " characters, 80 at most): choose a shorter one, such as C:\\Games\\" + g.Id + ".";
        else {
            var bn = Regex.Match(Path.GetFileName(b), @"\[(0100[0-9A-Fa-f]{12})\]"); var bv = Regex.Match(Path.GetFileName(b), @"\[v(\d+)\]");
            if (bn.Success && !bn.Groups[1].Value.Equals(s.TitleId, StringComparison.OrdinalIgnoreCase)) warn = "The base NSP's name says [" + bn.Groups[1].Value.ToUpper() + "]; " + g.Name + " is [" + s.TitleId + "].";
            else if (bv.Success && bv.Groups[1].Value != "0") warn = "The base NSP's name says [v" + bv.Groups[1].Value + "]: that looks like an update, not the base game.";
            if (s.NspUpdate && warn == null) {
                var un = Regex.Match(Path.GetFileName(u), @"\[(0100[0-9A-Fa-f]{12})\]");
                if (un.Success && !un.Groups[1].Value.Equals(s.NspUpdateId, StringComparison.OrdinalIgnoreCase)) warn = "The update NSP's name says [" + un.Groups[1].Value.ToUpper() + "]; the " + g.Name + " update is [" + s.NspUpdateId + "].";
            }
        }
        N<Button>("BtnNspConvert").IsEnabled = bad == null;
        string tk = bad == null && TitleKeys(k).Length > 0 ? ", with title.keys from the same folder" : "";
        N<TextBlock>("NspCheck").Text = bad ?? warn ?? "\u2713  Ready" + tk;
        N<TextBlock>("NspCheck").Foreground = Ui.Brush(bad != null ? Ui.Muted : warn != null ? Ui.Gold : Ui.Teal);
    }
    void StartConvert() {
        var g = romGame;
        var n = new NspJob { Base = T("NspBase"), Update = g.Rom.NspUpdate ? T("NspUpdate") : "", Keys = T("NspKeys"), Out = T("NspOut") };
        n.TitleKeys = TitleKeys(n.Keys);
        Roms.Set("_keys", n.Keys);
        CloseRomPicker();
        RunJobs(new List<Job> { new Job { G = g, Kind = "convert", Nsp = n } });
    }

    // ---------- file browser (for a controller: Windows' dialogs can't be used with one) ----------
    Grid fb; TextBlock fbKind, fbTitle, fbPath, fbCheck; StackPanel fbList; ScrollViewer fbScroll; Button fbUse, fbCancel;
    string fbDir, fbMode = "rom"; FolderRow fbRow;
    List<FbItem> fbItems = new List<FbItem>(); List<Border> fbRows = new List<Border>(); int fbIdx;
    void BuildFileBrowser() {
        fb = (Grid)XamlReader.Parse(ResText("FileBrowser.xaml"));
        Func<string, object> f = n => fb.FindName(n);
        fbKind = (TextBlock)f("FbKind"); fbTitle = (TextBlock)f("FbTitle"); fbPath = (TextBlock)f("FbPath"); fbCheck = (TextBlock)f("FbCheck");
        fbList = (StackPanel)f("FbList"); fbScroll = (ScrollViewer)f("FbScroll"); fbUse = (Button)f("FbUse"); fbCancel = (Button)f("FbCancel");
        fbUse.Style = (Style)W.FindResource("Btn"); fbUse.Background = Ui.Brush(Ui.Teal); fbUse.Foreground = Ui.Brush("#0A0E11");
        fbCancel.Style = (Style)W.FindResource("Btn");
        fbUse.Click += (s, e) => UseFbFolder(); fbCancel.Click += (s, e) => CloseFb();
        ((Rectangle)f("FbDim")).MouseLeftButtonDown += (s, e) => { CloseFb(); e.Handled = true; };
        N<Grid>("RomLayer").Children.Add(fb);
    }
    bool FbVisible() { return fb.Visibility == Visibility.Visible; }
    bool FbFiles() { return fbMode == "rom" && (romGame.Rom.Kind == "file" || romGame.Rom.Kind == "both"); }
    bool FbFolders() { return fbMode == "setfolder" || romGame.Rom.Kind == "folder" || romGame.Rom.Kind == "both"; }
    void OpenFbFolder(FolderRow r) {
        fbMode = "setfolder"; fbRow = r;
        // the browser lives on the game picker's layer: lift it over Settings while it's used there
        var rl = N<Grid>("RomLayer"); rl.Visibility = Visibility.Visible; rl.Opacity = 1;
        foreach (UIElement c in rl.Children) if (c != fb) c.Visibility = Visibility.Collapsed;
        Panel.SetZIndex(rl, 10);
        fbKind.Text = r.Label.ToUpper(); fbTitle.Text = "Choose the folder";
        fb.Visibility = Visibility.Visible;
        LoadFb(Directory.Exists(r.Box.Text) ? r.Box.Text : null, null);
    }
    void OpenFb() {
        fbMode = "rom";
        fbKind.Text = romGame.Name.ToUpper();
        fbTitle.Text = FbFiles() ? "Choose your game file" : "Choose your game folder";
        fb.Visibility = Visibility.Visible;
        string cur = StartDir(N<TextBox>("RomPath").Text);
        LoadFb(cur, null);
        SetHints();
    }
    void CloseFb() {
        fb.Visibility = Visibility.Collapsed;
        if (fbMode == "setfolder") {
            var rl = N<Grid>("RomLayer"); rl.Visibility = Visibility.Collapsed; Panel.SetZIndex(rl, 0);
            foreach (UIElement c in rl.Children) if (c != fb) c.Visibility = Visibility.Visible;
            fbMode = "rom";
        }
        SetHints();
    }
    void LoadFb(string dir, string pick) {
        fbDir = dir; fbItems = new List<FbItem>();
        if (dir == null) {
            fbPath.Text = "This PC";
            string home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
            var recent = new List<string>();
            if (fbMode == "rom") { string r = StartDir(Roms.Get(romGame.Id)); if (r != null) recent.Add(r); }
            foreach (var p in recent) fbItems.Add(new FbItem { Kind = "dir", Path = p, Name = Path.GetFileName(p.TrimEnd('\\')), Note = "Used before" });
            foreach (var p in new[] { Path.Combine(home, "Downloads"), Path.Combine(home, "Desktop"), Path.Combine(home, "Documents") })
                if (Directory.Exists(p)) fbItems.Add(new FbItem { Kind = "dir", Path = p, Name = Path.GetFileName(p) });
            foreach (var d in DriveInfo.GetDrives()) {
                try { if (d.IsReady) fbItems.Add(new FbItem { Kind = "drive", Path = d.RootDirectory.FullName, Name = d.Name.TrimEnd('\\') + "  " + d.VolumeLabel,
                    Note = string.Format("{0:N0} GB free", d.AvailableFreeSpace / 1073741824.0) }); } catch { }
            }
        } else {
            fbPath.Text = dir;
            fbItems.Add(new FbItem { Kind = "up", Path = Path.GetDirectoryName(dir.TrimEnd('\\')), Name = ".. (up one folder)" });
            try {
                foreach (var d in new DirectoryInfo(dir).GetDirectories().Where(x => (x.Attributes & FileAttributes.Hidden) == 0).OrderBy(x => x.Name))
                    fbItems.Add(new FbItem { Kind = "dir", Path = d.FullName, Name = d.Name });
                if (FbFiles()) {
                    var ext = romGame.Rom.Ext;
                    foreach (var fi in new DirectoryInfo(dir).GetFiles().Where(x => ext.Contains(x.Extension.ToLowerInvariant())).OrderBy(x => x.Name))
                        fbItems.Add(new FbItem { Kind = "file", Path = fi.FullName, Name = fi.Name, Note = string.Format("{0:N1} GB", fi.Length / 1073741824.0) });
                }
            } catch (Exception e) { fbItems.Add(new FbItem { Kind = "none", Name = "Can't open this folder: " + e.Message }); }
        }
        fbList.Children.Clear(); fbRows = new List<Border>();
        foreach (var it in fbItems) {
            var row = new Grid();
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(30) }); row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) }); row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            string glyph = it.Kind == "file" ? "\uE8A5" : it.Kind == "drive" ? "\uEDA2" : it.Kind == "up" ? "\uE74A" : "\uED25";
            row.Children.Add(new TextBlock { Text = glyph, FontFamily = Ui.Mdl, FontSize = 14, Foreground = Ui.Brush(it.Kind == "file" ? Ui.Teal : Ui.Muted), VerticalAlignment = VerticalAlignment.Center });
            var name = new TextBlock { Text = it.Name, FontSize = 13.5, Foreground = Ui.Brush("#E8E6DF"), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
            Grid.SetColumn(name, 1); row.Children.Add(name);
            if (it.Note != null) { var n = new TextBlock { Text = it.Note, FontSize = 11.5, Foreground = Ui.Brush(Ui.Dim), VerticalAlignment = VerticalAlignment.Center }; Grid.SetColumn(n, 2); row.Children.Add(n); }
            var b = new Border { Child = row, Padding = new Thickness(10, 7, 12, 7), CornerRadius = new CornerRadius(8), Cursor = Cursors.Hand, Background = Brushes.Transparent };
            var item = it; int idx = fbRows.Count;
            b.MouseLeftButtonUp += (s, e) => { SelectFb(idx); };
            b.MouseLeftButtonDown += (s, e) => { if (e.ClickCount == 2) { SelectFb(idx); EnterFb(); } };
            fbRows.Add(b); fbList.Children.Add(b);
        }
        int start = pick != null ? Math.Max(0, fbItems.FindIndex(i => string.Equals(i.Path, pick, StringComparison.OrdinalIgnoreCase))) : (dir != null && fbItems.Count > 1 ? 1 : 0);
        SelectFb(start);
        CheckFbHere();
    }
    void SelectFb(int i) {
        if (fbRows.Count == 0) return;
        int was = fbIdx;
        fbIdx = Math.Max(0, Math.Min(fbRows.Count - 1, i));
        if (fbIdx != was) Sound.Play(Sfx.Move);
        for (int k = 0; k < fbRows.Count; k++) fbRows[k].Background = Ui.Brush(k == fbIdx ? "#203039" : "#00000000");
        fbRows[fbIdx].BringIntoView();
    }
    void CheckFbHere() {
        bool can = fbDir != null && FbFolders();
        fbUse.Visibility = can ? Visibility.Visible : Visibility.Collapsed;
        if (fbMode == "rom" && fbDir != null && FbFolders()) {
            var r = RomCheck.Test(romGame.Rom, fbDir);
            fbCheck.Text = r.Ok ? "\u2713  This folder has the game in it: X (or Use this folder) chooses it." : r.Text; fbCheck.Foreground = Ui.Brush(r.Ok ? Ui.Teal : Ui.Muted);
        } else fbCheck.Text = fbDir == null ? "Pick a place to look in." : FbFiles() ? "Pick your game file (" + string.Join(", ", romGame.Rom.Ext) + ")." : "";
        if (fbCheck.Foreground == null) fbCheck.Foreground = Ui.Brush(Ui.Muted);
    }
    void EnterFb() {
        if (fbIdx >= fbItems.Count) return;
        var it = fbItems[fbIdx];
        if (it.Kind == "file") { N<TextBox>("RomPath").Text = it.Path; CloseFb(); return; }
        if (it.Kind == "up") { BackFb(); return; }
        if (it.Kind == "none") return;
        LoadFb(it.Path, null);
    }
    void BackFb() {
        if (fbDir == null) { CloseFb(); return; }
        string parent = Path.GetDirectoryName(fbDir.TrimEnd('\\'));
        LoadFb(parent == null || parent.Length == 0 ? null : parent, fbDir);
    }
    void UseFbFolder() {
        if (fbDir == null) return;
        if (fbMode == "setfolder") { fbRow.Box.Text = fbDir; CloseFb(); return; }
        N<TextBox>("RomPath").Text = fbDir;
        if (romBetter != null && Paths.Under(romBetter, fbDir)) N<TextBox>("RomPath").Text = romBetter;
        CloseFb();
    }
    bool FbKey(Key k) {
        switch (k) {
            case Key.Up: SelectFb(fbIdx - 1); break;
            case Key.Down: SelectFb(fbIdx + 1); break;
            case Key.PageUp: SelectFb(fbIdx - 8); break;
            case Key.PageDown: SelectFb(fbIdx + 8); break;
            case Key.Enter: EnterFb(); break;
            case Key.Right: { var it = fbIdx < fbItems.Count ? fbItems[fbIdx] : null; if (it != null && (it.Kind == "dir" || it.Kind == "drive")) EnterFb(); break; }
            case Key.Back: BackFb(); break;
            case Key.Left: if (fbDir != null) BackFb(); break;
            case Key.Escape: CloseFb(); break;
            default: return false;
        }
        SetHints();
        return true;
    }
}

// Checks a picked file or folder against what the game's setup reads
class RomResult { public bool Ok; public string Text, Color, Better; }
static class RomCheck {
    // a Switch game's title ID, from exefs\main.npdm (the program ID in its ACI0 section)
    static string NpdmTitle(string dir) {
        string p = Path.Combine(dir, @"exefs\main.npdm");
        if (!File.Exists(p)) return null;
        try {
            var b = File.ReadAllBytes(p);
            int i = System.Text.Encoding.ASCII.GetString(b).IndexOf("ACI0");
            if (i < 0 || i + 0x18 > b.Length) return null;
            return BitConverter.ToUInt64(b, i + 0x10).ToString("X16");
        } catch { return null; }
    }
    static bool Match(RomSpec s, string dir, out string[] set, out string other) {
        set = null; other = null;
        foreach (var need in s.FolderNeeds) {
            if (need.All(n => File.Exists(Path.Combine(dir, n)) || Directory.Exists(Path.Combine(dir, n)))) {
                if (s.TitleId != null) { string id = NpdmTitle(dir); if (id != null && id != s.TitleId) { other = id; return false; } }
                set = need; return true;
            }
        }
        return false;
    }
    public static RomResult Test(RomSpec s, string path) {
        path = (path ?? "").Trim().Trim('"');
        if (path.Length == 0) return new RomResult { Text = "Choose your game file or folder.", Color = Ui.Muted };
        if (File.Exists(path)) {
            var fi = new FileInfo(path);
            if (s.Kind == "folder") return new RomResult { Text = "This game needs a folder, not a file: " + string.Join(", ", s.Formats) + ".", Color = Ui.Red };
            string ext = fi.Extension.ToLowerInvariant();
            if (!s.Ext.Contains(ext)) return new RomResult { Text = ext + " files aren't accepted. Use " + string.Join(", ", s.Ext) + (s.Kind == "both" ? " or a game folder" : "") + ".", Color = Ui.Red };
            string size = string.Format("{0:N1} GB", fi.Length / 1073741824.0);
            if ((ext == ".wux" || ext == ".wud") && !File.Exists(Path.ChangeExtension(fi.FullName, ".key")))
                return new RomResult { Ok = true, Color = Ui.Gold, Text = "\u2713  " + fi.Name + " (" + size + "). Its setup also asks for the disc key (put it next to the image as " + Path.GetFileNameWithoutExtension(fi.Name) + ".key to have it found) and the Wii U common key." };
            return new RomResult { Ok = true, Text = "\u2713  " + fi.Name + " (" + size + ")" + DiscTool.Note(s, fi.FullName), Color = Ui.Teal };
        }
        if (!Directory.Exists(path)) return new RomResult { Text = "That file or folder doesn't exist.", Color = Ui.Red };
        if (s.Kind == "file") return new RomResult { Text = "This game needs a disc image file: " + string.Join(", ", s.Ext) + ".", Color = Ui.Red };
        string[] set; string other;
        if (Match(s, path, out set, out other))
            return new RomResult { Ok = true, Color = Ui.Teal, Text = "\u2713  Folder with " + string.Join(", ", set) + (s.TitleId != null ? ", title ID " + s.TitleId : "") };
        if (other != null) return new RomResult { Text = "This is a different game (title ID " + other + "); this one is " + s.TitleId + ".", Color = Ui.Red };
        try {
            foreach (var sub in Directory.GetDirectories(path)) {
                string[] s2; string o2;
                if (Match(s, sub, out s2, out o2)) return new RomResult { Text = "The game is one folder deeper, in \"" + Path.GetFileName(sub) + "\". Choose that folder.", Color = Ui.Gold, Better = sub };
            }
        } catch { }
        return new RomResult { Text = "This folder doesn't have the game in it: it needs " + string.Join(", or ", s.FolderNeeds.Select(n => string.Join(" + ", n))) + ".", Color = Ui.Red };
    }
    // every NSP starts with "PFS0": says why a file isn't one (archives renamed to .nsp are common), or null
    public static string NspProblem(string path) {
        var b = new byte[32]; long len;
        try { using (var fs = File.OpenRead(path)) { fs.Read(b, 0, 32); len = fs.Length; } } catch (Exception e) { return "can't be read: " + e.Message; }
        string magic = System.Text.Encoding.ASCII.GetString(b, 0, 4);
        if (magic == "PFS0") return null;
        string kind = b[0] == 0x37 && b[1] == 0x7A && b[2] == 0xBC && b[3] == 0xAF ? "7-Zip archive" : magic == "PK\u0003\u0004" ? "ZIP archive"
                    : magic == "Rar!" ? "RAR archive" : magic == "NCZS" || magic == "NCZB" ? "NSZ (compressed NSP)" : null;
        if (kind == "7-Zip archive") {
            ulong want = 32 + BitConverter.ToUInt64(b, 12) + BitConverter.ToUInt64(b, 20);
            if ((ulong)len < want) return string.Format("is a 7-Zip archive renamed to .nsp, and an incomplete download: {0:N0} of {1:N0} MB. Download it again, then unpack it and choose the .nsp inside.", len / 1048576.0, want / 1048576.0);
        }
        return kind != null ? "is a " + kind + " renamed to .nsp, not an NSP. Unpack it first (with 7-Zip, for example) and choose the .nsp that comes out." : "isn't an NSP (an NSP starts with PFS0).";
    }
}
}
