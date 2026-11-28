// Flip book: draw little animations page by page, like the corner of a school notebook, with the controller or the
// mouse. The page before shows faintly under the one you draw on (see-through), so each drawing can move on a little
// from the last; Play flips through them as a cartoon. Saved to Pictures\Recomp Launcher\Flip book\ as an animated
// GIF (to share) and a sheet of its pages with a few details (to open again and go on drawing).
//
// The screen, in the launcher style's own look (StyleKit.cs): the notebook in the middle, the tools down the left,
// the pages along the bottom, Play and Save at the top, and the buttons that work right now along the very bottom.
// Three places, as on a console's drawing app:
//   Drawing   the stick moves the pen (the further, the faster); hold A to draw with the tool, hold X to rub out;
//             LB / RB turn to the page before or after; LT undoes; RT plays or stops; Y goes to the tools,
//             down on the d-pad to the pages; Menu saves; B leaves (twice when it isn't saved)
//   Tools     up / down pick a tool, left / right change it (colour, size, speed), A uses it; B back to drawing
//   Pages     left / right pick a page; A draws on it; X copies it; Y takes it out; the + at the end adds a page
// Mouse: draw with the left button, rub out with the right, the wheel turns the pages; click the tools and pages.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Threading;
using Path = System.IO.Path;

namespace RecompLauncher {

partial class Shell {
    const int FW = 256, FH = 192, FScale = 3;
    static readonly string[] FlipInks = { "#141414", "#e8453c", "#2f6ae0", "#3fa34d", "#ffb81c", "#9b4ce0", "#ff6ec7", "#ffffff" };
    static readonly string[] FlipInkNames = { "Black", "Red", "Blue", "Green", "Yellow", "Purple", "Pink", "White" };
    static readonly string[] FlipPapers = { "#fbfaf4", "#f4ead2", "#202326" };
    static readonly string[] FlipPaperNames = { "White", "Cream", "Black" };
    static readonly int[] FlipSpeeds = { 2, 4, 6, 8, 12, 15, 20 };
    static readonly int[] FlipSizes = { 1, 2, 4, 7 };
    // the tools, top to bottom: id, glyph, name
    static readonly string[][] FlipTools = {
        new[] { "pen", "", "Pen" }, new[] { "eraser", "", "Rubber" }, new[] { "ink", "", "Colour" }, new[] { "size", "", "Size" },
        new[] { "onion", "", "See-through" }, new[] { "paper", "", "Paper" }, new[] { "speed", "", "Speed" }, new[] { "undo", "", "Undo" }, new[] { "clear", "", "Clear page" } };
    Grid flLayer, flStage, flBook; Image flImage, flOnion; Rectangle flPaper, flLines; Ellipse flCursor;
    TextBlock flTitle, flPageText, flMsg, flPlayText, flSpeedText; StackPanel flStrip, flToolCol, flHints; ScrollViewer flStripScroll; Border flPlayBtn, flSaveBtn;
    readonly List<Border> flToolBtns = new List<Border>(); Border flInkDot; Ellipse flSizeDot; WrapPanel flInkPop;
    WriteableBitmap flBmp, flOnionBmp;
    readonly List<uint[]> flFrames = new List<uint[]>(); readonly List<uint[]> flUndo = new List<uint[]>();
    int flIdx, flInk, flSize = 1, flSpeed = 3, flPaperIdx, flTool, flPick; double flX = FW / 2, flY = FH / 2, flLastX = -1, flLastY = -1;
    string flZone = "draw";   // draw, tools, pages
    bool flChanged, flLeaveAsked, flClearAsked, flDeleteAsked, flPlaying, flOnionOn = true, flMouse, flEraser; int flPrevBits; string flFile;
    DispatcherTimer flPlayTimer; int flPlayAt;
    bool FlipOpen { get { return flLayer != null && flLayer.Visibility == Visibility.Visible; } }
    static string FlipDir { get { return Path.Combine(Brand.Pictures, "Flip book"); } }

    // ---------- building the screen ----------
    Border FlPill(UIElement child, Action act) {
        var b = new Border { CornerRadius = new CornerRadius(KitRadius(22)), Padding = new Thickness(18, 9, 18, 9), Background = GlassFill(0x22), BorderBrush = GlassRim(), BorderThickness = new Thickness(1.2),
            Child = child, Cursor = Cursors.Hand, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(8, 0, 0, 0) };
        b.MouseLeftButtonUp += (s, e) => act();
        return b;
    }
    static StackPanel FlGlyphText(string glyph, string text, out TextBlock label) {
        var sp = new StackPanel { Orientation = Orientation.Horizontal };
        sp.Children.Add(new TextBlock { Text = glyph, FontFamily = Ui.Mdl, FontSize = 15, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 9, 0), Foreground = Ui.Brush(Ui.Text) });
        label = new TextBlock { Text = text, FontSize = 15, FontFamily = Ui.Semi, VerticalAlignment = VerticalAlignment.Center, Foreground = Ui.Brush(Ui.Text) };
        sp.Children.Add(label);
        return sp;
    }
    void BuildFlipBook() {
        if (flLayer != null) return;
        bool light = Theme.Current.Light;
        flLayer = new Grid { Visibility = Visibility.Collapsed, Background = Ui.Brush("#090C0F") };
        flLayer.Children.Add(StyleBackdrop(0.8));
        var root = new Grid { Width = 1280, Height = 780 };
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(84) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(112) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(56) });
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(150) });
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(150) });

        // the top: the name and the page on the left, Play and Save on the right
        var top = new Grid { Margin = new Thickness(40, 18, 40, 0) }; Grid.SetColumnSpan(top, 3);
        var names = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        names.Children.Add(new TextBlock { Text = "FLIP BOOK", FontSize = 11, FontWeight = FontWeights.Bold, Foreground = Ui.Brush(Ui.Teal) });
        flTitle = new TextBlock { FontSize = 24, FontFamily = new FontFamily("Segoe UI Black"), Foreground = Ui.Brush(Ui.Text), TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 420, HorizontalAlignment = HorizontalAlignment.Left };
        names.Children.Add(flTitle);
        top.Children.Add(names);
        flPageText = new TextBlock { FontSize = 20, FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Text), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        top.Children.Add(flPageText);
        var right = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
        var speed = new StackPanel { Orientation = Orientation.Horizontal };
        var slower = new TextBlock { Text = "", FontFamily = Ui.Mdl, FontSize = 12, Foreground = Ui.Brush(Ui.Text), VerticalAlignment = VerticalAlignment.Center, Cursor = Cursors.Hand, Margin = new Thickness(0, 0, 10, 0) };
        slower.MouseLeftButtonUp += (s, e) => { e.Handled = true; FlSpeed(-1); };
        flSpeedText = new TextBlock { FontSize = 14, FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Text), VerticalAlignment = VerticalAlignment.Center, MinWidth = 58, TextAlignment = TextAlignment.Center };
        var faster = new TextBlock { Text = "", FontFamily = Ui.Mdl, FontSize = 12, Foreground = Ui.Brush(Ui.Text), VerticalAlignment = VerticalAlignment.Center, Cursor = Cursors.Hand, Margin = new Thickness(10, 0, 0, 0) };
        faster.MouseLeftButtonUp += (s, e) => { e.Handled = true; FlSpeed(1); };
        speed.Children.Add(slower); speed.Children.Add(flSpeedText); speed.Children.Add(faster);
        right.Children.Add(FlPill(speed, () => { }));
        flPlayBtn = FlPill(FlGlyphText("", "Play", out flPlayText), FlTogglePlay); right.Children.Add(flPlayBtn);
        TextBlock saveText; flSaveBtn = FlPill(FlGlyphText("", "Save", out saveText), FlSave); right.Children.Add(flSaveBtn);
        top.Children.Add(right);
        root.Children.Add(top);

        // the tools, down the left
        flToolCol = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        for (int i = 0; i < FlipTools.Length; i++) {
            int k = i; var t = FlipTools[i];
            var face = new Grid { Width = 32, Height = 28 };
            if (t[0] == "ink") { flInkDot = new Border { Width = 22, Height = 22, CornerRadius = new CornerRadius(11), BorderThickness = new Thickness(2), BorderBrush = Brushes.White, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center }; face.Children.Add(flInkDot); }
            else if (t[0] == "size") { flSizeDot = new Ellipse { Fill = Ui.Brush(Ui.Text), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center }; face.Children.Add(flSizeDot); }
            else face.Children.Add(new TextBlock { Text = t[1], FontFamily = Ui.Mdl, FontSize = 21, Foreground = Ui.Brush(Ui.Text), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center });
            var sp = new StackPanel();
            sp.Children.Add(face);
            sp.Children.Add(new TextBlock { Text = t[2], FontSize = 11, FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Text), HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 1, 0, 0) });
            var b = new Border { Width = 92, Padding = new Thickness(0, 2, 0, 3), Margin = new Thickness(0, 0, 0, 2), CornerRadius = new CornerRadius(KitRadius(20)), Child = sp, Cursor = Cursors.Hand,
                BorderThickness = new Thickness(2.5), BorderBrush = Brushes.Transparent, HorizontalAlignment = HorizontalAlignment.Center };
            b.MouseLeftButtonUp += (s, e) => { flTool = k; FlUseTool(0, true); };
            flToolBtns.Add(b); flToolCol.Children.Add(b);
        }
        var toolPane = new Border { Child = flToolCol, CornerRadius = new CornerRadius(KitRadius(30)), Background = GlassFill(0x18), BorderBrush = GlassRim(), BorderThickness = new Thickness(1.2),
            Padding = new Thickness(6, 8, 6, 6), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 4, 0, 4) };
        Grid.SetRow(toolPane, 1); root.Children.Add(toolPane);
        // the colours, shown beside the tools while Colour is picked
        flInkPop = new WrapPanel { Width = 2 * 46, Visibility = Visibility.Collapsed };
        for (int i = 0; i < FlipInks.Length; i++) {
            int k = i;
            var sw = new Border { Width = 36, Height = 36, CornerRadius = new CornerRadius(18), Margin = new Thickness(5), Background = Ui.Brush(FlipInks[i]), BorderThickness = new Thickness(3), Cursor = Cursors.Hand, ToolTip = FlipInkNames[i] };
            sw.MouseLeftButtonUp += (s, e) => { FlInk(k); Sound.Play(Sfx.Select); };
            flInkPop.Children.Add(sw);
        }
        var inkPane = new Border { Child = flInkPop, CornerRadius = new CornerRadius(KitRadius(24)), Background = GlassFill(0x22), BorderBrush = GlassRim(), BorderThickness = new Thickness(1.2), Padding = new Thickness(6),
            HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(-2, 0, 0, 0) };
        inkPane.SetBinding(UIElement.VisibilityProperty, new System.Windows.Data.Binding("Visibility") { Source = flInkPop });
        Grid.SetRow(inkPane, 1); Grid.SetColumn(inkPane, 1); root.Children.Add(inkPane);

        // the notebook: rings along the top, the page (its paper, faint lines, the page before, this page, the pen)
        flStage = new Grid { Width = FW * FScale, Height = FH * FScale, Cursor = Cursors.None, ClipToBounds = true };
        flPaper = new Rectangle { Fill = Ui.Brush(FlipPapers[0]) };
        flStage.Children.Add(flPaper);
        flLines = new Rectangle { IsHitTestVisible = false };
        flStage.Children.Add(flLines);
        flOnionBmp = new WriteableBitmap(FW, FH, 96, 96, PixelFormats.Bgra32, null);
        flOnion = new Image { Source = flOnionBmp, Stretch = Stretch.Fill, Opacity = 0.22 };
        RenderOptions.SetBitmapScalingMode(flOnion, BitmapScalingMode.NearestNeighbor);
        flStage.Children.Add(flOnion);
        flBmp = new WriteableBitmap(FW, FH, 96, 96, PixelFormats.Bgra32, null);
        flImage = new Image { Source = flBmp, Stretch = Stretch.Fill };
        RenderOptions.SetBitmapScalingMode(flImage, BitmapScalingMode.NearestNeighbor);
        flStage.Children.Add(flImage);
        flCursor = new Ellipse { HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, StrokeThickness = 1.5, IsHitTestVisible = false,
            Effect = new DropShadowEffect { BlurRadius = 4, ShadowDepth = 0, Opacity = 0.8, Color = Colors.Black } };
        flStage.Children.Add(flCursor);
        flStage.MouseLeftButtonDown += (s, e) => { flMouse = true; flStage.CaptureMouse(); FlStartStroke(); FlMouseAt(e.GetPosition(flStage), flEraser); FlZone("draw"); };
        flStage.MouseRightButtonDown += (s, e) => { flMouse = true; flStage.CaptureMouse(); FlStartStroke(); FlMouseAt(e.GetPosition(flStage), true); FlZone("draw"); };
        flStage.MouseMove += (s, e) => {
            var p = e.GetPosition(flStage);
            if (flMouse && (e.LeftButton == MouseButtonState.Pressed || e.RightButton == MouseButtonState.Pressed)) FlMouseAt(p, flEraser || e.RightButton == MouseButtonState.Pressed);
            else { flX = p.X / FScale; flY = p.Y / FScale; FlPlaceCursor(); }
        };
        MouseButtonEventHandler up = (s, e) => { flMouse = false; flLastX = -1; flStage.ReleaseMouseCapture(); };
        flStage.MouseLeftButtonUp += up; flStage.MouseRightButtonUp += up;
        flStage.MouseWheel += (s, e) => { FlStep(e.Delta < 0 ? 1 : -1); e.Handled = true; };
        var page = new Border { CornerRadius = new CornerRadius(10), ClipToBounds = true, Child = flStage };
        page.Clip = new RectangleGeometry(new Rect(0, 0, FW * FScale, FH * FScale), 10, 10);
        flBook = new Grid { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = new TranslateTransform() };
        // pages stacked behind: the book's thickness
        for (int i = 3; i >= 1; i--)
            flBook.Children.Add(new Border { Width = FW * FScale, Height = FH * FScale, CornerRadius = new CornerRadius(10), Background = Ui.Brush(light ? "#e4e4e8" : "#c9ccc8"), Opacity = 0.35 + 0.15 * (3 - i),
                RenderTransform = new TranslateTransform(i * 4, i * 5) });
        var shadow = new Border { CornerRadius = new CornerRadius(10), Background = Brushes.Black, Effect = new DropShadowEffect { BlurRadius = 30, ShadowDepth = 8, Opacity = 0.45, Color = Colors.Black } };
        flBook.Children.Add(shadow); flBook.Children.Add(page);
        // the rings of the binding along the top edge
        var rings = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, -14, 0, 0), IsHitTestVisible = false };
        for (int i = 0; i < 14; i++) {
            var ring = new Grid { Width = 22, Height = 28, Margin = new Thickness(16, 0, 16, 0) };
            ring.Children.Add(new Ellipse { Width = 10, Height = 10, Fill = Ui.Brush("#0A0E11"), VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, 0, 2) });
            ring.Children.Add(new Border { Width = 8, Height = 22, CornerRadius = new CornerRadius(4), VerticalAlignment = VerticalAlignment.Top, Background = new LinearGradientBrush(Color.FromRgb(0xe6, 0xe8, 0xec), Color.FromRgb(0x8a, 0x8f, 0x98), 0),
                Effect = new DropShadowEffect { BlurRadius = 4, ShadowDepth = 1, Opacity = 0.4, Color = Colors.Black } });
            rings.Children.Add(ring);
        }
        flBook.Children.Add(rings);
        var bookHost = new Viewbox { Child = flBook, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly, Margin = new Thickness(10, 26, 10, 10) };
        Grid.SetRow(bookHost, 1); Grid.SetColumn(bookHost, 1); root.Children.Add(bookHost);

        // the pages along the bottom
        flStrip = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(12, 0, 12, 0) };
        flStripScroll = new ScrollViewer { Content = flStrip, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, Focusable = false };
        var stripPane = new Border { Child = flStripScroll, CornerRadius = new CornerRadius(KitRadius(26)), Background = GlassFill(0x14), BorderBrush = GlassRim(), BorderThickness = new Thickness(1.2),
            Padding = new Thickness(6, 8, 6, 8), Margin = new Thickness(40, 6, 40, 6) };
        Grid.SetRow(stripPane, 2); Grid.SetColumnSpan(stripPane, 3); root.Children.Add(stripPane);

        // the bottom line: what was done (or what to do), and the buttons that work now
        flMsg = new TextBlock { FontSize = 13, FontFamily = Ui.Semi, Foreground = Ui.Brush(Ui.Gold), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(44, 0, 0, 0), TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 520, HorizontalAlignment = HorizontalAlignment.Left };
        Grid.SetRow(flMsg, 3); Grid.SetColumnSpan(flMsg, 3); root.Children.Add(flMsg);
        flHints = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 36, 0) };
        Grid.SetRow(flHints, 3); Grid.SetColumnSpan(flHints, 3); root.Children.Add(flHints);

        flLayer.Children.Add(new Viewbox { Child = root, Stretch = Stretch.Uniform });
        N<Grid>("Clipped").Children.Add(flLayer);
        W.RegisterName("FlipLayer", flLayer);
        ApplyScale();
        flPlayTimer = new DispatcherTimer();
        flPlayTimer.Tick += (s, e) => { flPlayAt = (flPlayAt + 1) % flFrames.Count; FlShow(flPlayAt, false); };
    }
    // the faint lines on the paper, as in a notebook (lighter on black paper)
    Brush FlLinesBrush() {
        var dg = new DrawingGroup();
        using (var dc = dg.Open()) {
            dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, 10, 36));
            var line = new SolidColorBrush(flPaperIdx == 2 ? Color.FromArgb(0x26, 255, 255, 255) : Color.FromArgb(0x30, 0x5a, 0x8f, 0xd6));
            dc.DrawRectangle(line, null, new Rect(0, 35, 10, 1));
        }
        var b = new DrawingBrush(dg) { TileMode = TileMode.Tile, Viewport = new Rect(0, 0, 10, 36), ViewportUnits = BrushMappingMode.Absolute, Stretch = Stretch.None }; b.Freeze();
        return b;
    }

    // ---------- the list of flip books, to start one or open one ----------
    ListPage flPage;
    void OpenFlipBooks() {
        if (flPage == null) {
            flPage = MakeListPage("FlipPage", "FLIP BOOK", "Flip book", 560, null);
            flPage.Fill = () => {
                flPage.Sub.Text = "Draw a little animation, page by page. Saved in Pictures\\Cove\\Flip book.";
                var rows = new List<ListRow> { new ListRow { Glyph = "", C1 = "#ff6ec7", C2 = "#ffb81c", Title = "New flip book", Text = "An empty notebook", Do = () => { CloseListPage(); FlOpen(null); } } };
                try {
                    if (Directory.Exists(FlipDir))
                        foreach (var f in new DirectoryInfo(FlipDir).GetFiles("*.flip.png").OrderByDescending(x => x.LastWriteTime).Take(40)) {
                            var file = f.FullName; ImageSource pic = null;
                            try { var gif = file.Replace(".flip.png", ".gif"); var bi = new BitmapImage(); bi.BeginInit(); bi.UriSource = new Uri(File.Exists(gif) ? gif : file); bi.DecodePixelWidth = 92; bi.CacheOption = BitmapCacheOption.OnLoad; bi.EndInit(); bi.Freeze(); pic = bi; } catch { }
                            rows.Add(new ListRow { Pic = pic, Title = Path.GetFileName(file).Replace(".flip.png", ""), Text = f.LastWriteTime.ToString("d MMM yyyy, HH:mm"), Do = () => { CloseListPage(); FlOpen(file); } });
                        }
                } catch { }
                FillRows(flPage, rows, "");
            };
        }
        OpenListPage(flPage);
    }

    // ---------- opening, leaving ----------
    void FlOpen(string file) {
        BuildFlipBook();
        flFrames.Clear(); flUndo.Clear(); flIdx = 0; flChanged = false; flLeaveAsked = false; flClearAsked = false; flDeleteAsked = false; flFile = file; flEraser = false;
        flSpeed = 3; flPaperIdx = 0; flPrevBits = padPrev; flTool = 0;   // the A that opened it doesn't draw
        if (file != null && !FlLoad(file)) { FlSay("Couldn't open that one; here's a new one."); flFile = null; } else FlSay("");
        if (flFrames.Count == 0) flFrames.Add(new uint[FW * FH]);
        flTitle.Text = flFile != null ? Path.GetFileName(flFile).Replace(".flip.png", "") : "New flip book";
        FlApplyPaper();
        flX = FW / 2; flY = FH / 2; FlInk(flPaperIdx == 2 ? 7 : 0); FlShow(0, true);
        FlZone("draw");
        flLayer.Visibility = Visibility.Visible;
        flLayer.BeginAnimation(UIElement.OpacityProperty, Anim(1, 220, 0));
        Sound.Play(Sfx.Open);
        SetHints();
    }
    void FlClose() {
        if (!FlipOpen) return;
        FlStop();
        Sound.Play(Sfx.Back);
        var a = Anim(0, 180); a.Completed += (s, e) => { flLayer.Visibility = Visibility.Collapsed; SetHints(); };
        flLayer.BeginAnimation(UIElement.OpacityProperty, a);
    }
    void FlLeave() {
        if (flChanged && !flLeaveAsked) { flLeaveAsked = true; FlSay("Not saved yet. Press B again to leave without saving, or Menu to save."); Sound.Play(Sfx.Bump); return; }
        FlClose();
    }
    void FlSay(string text) { if (flMsg != null) flMsg.Text = text ?? ""; }

    // ---------- where the controller is: drawing, the tools or the pages ----------
    void FlZone(string z) {
        flZone = z;
        if (z == "pages") flPick = flIdx;
        flInkPop.Visibility = z == "tools" && FlipTools[flTool][0] == "ink" ? Visibility.Visible : Visibility.Collapsed;
        FlMarkTools(); FlStripFill(); FlFillHints();
    }
    void FlMarkTools() {
        for (int i = 0; i < flToolBtns.Count; i++) {
            string id = FlipTools[i][0];
            bool active = (id == "pen" && !flEraser) || (id == "eraser" && flEraser) || (id == "onion" && flOnionOn);
            bool focus = flZone == "tools" && i == flTool;
            flToolBtns[i].Background = active ? AccentPill(0xC0) : Brushes.Transparent;
            flToolBtns[i].BorderBrush = focus ? Ui.Brush(Ui.Text) : Brushes.Transparent;
            flToolBtns[i].Effect = focus ? new DropShadowEffect { BlurRadius = 18, ShadowDepth = 0, Opacity = 0.7, Color = Ui.Col(Ui.Teal) } : null;
        }
        for (int k = 0; k < flInkPop.Children.Count; k++) ((Border)flInkPop.Children[k]).BorderBrush = k == flInk ? Brushes.White : Brushes.Transparent;
        flInkDot.Background = Ui.Brush(FlipInks[flInk]);
        double d = 5 + FlipSizes[flSize] * 2.4; flSizeDot.Width = flSizeDot.Height = d;
    }
    // the buttons along the bottom, for where the controller is now
    void FlFillHints() {
        flHints.Children.Clear();
        string[][] h = flZone == "tools"
            ? new[] { new[] { "✛", "Tool" }, new[] { "A", FlToolA() }, FlToolLR(), new[] { "B", "Back to drawing" } }
            : flZone == "pages"
            ? new[] { new[] { "✛", "Page" }, new[] { "A", flPick >= flFrames.Count ? "New page" : "Draw on it" }, new[] { "X", "Copy page" }, new[] { "Y", flDeleteAsked ? "Again: take out" : "Take out" }, new[] { "B", "Back to drawing" } }
            : new[] { new[] { "A", flEraser ? "Rub out" : "Draw" }, new[] { "LB", "Page" }, new[] { "RB", "Page" }, new[] { "RT", flPlaying ? "Stop" : "Play" }, new[] { "LT", "Undo" }, new[] { "Y", "Tools" }, new[] { "▼", "Pages" }, new[] { "≡", "Save" }, new[] { "B", "Leave" } };
        foreach (var x in h) if (x != null) flHints.Children.Add(Hint(x[0], x[1]));
    }
    string FlToolA() {
        switch (FlipTools[flTool][0]) {
            case "pen": return "Draw with it"; case "eraser": return "Rub out with it"; case "ink": return "Draw in it"; case "size": return "Draw with it";
            case "onion": return flOnionOn ? "Turn off" : "Turn on"; case "paper": return "Next paper"; case "speed": return flPlaying ? "Stop" : "Play"; case "undo": return "Undo"; default: return flClearAsked ? "Again: clear" : "Clear";
        }
    }
    string[] FlToolLR() {
        switch (FlipTools[flTool][0]) {
            case "ink": return new[] { "◀▶", "Colour" };
            case "size": return new[] { "◀▶", "Size" };
            case "paper": return new[] { "◀▶", "Paper" };
            case "speed": return new[] { "◀▶", "Speed" };
            default: return null;
        }
    }
    // a tool: d = -1 / +1 changes it (colour, size, paper), d = 0 uses it (A, or a click)
    void FlUseTool(int d, bool clicked) {
        string id = FlipTools[flTool][0];
        if (d != 0) {
            if (id == "ink") { FlInk(flInk + d); Sound.Play(Sfx.Move); }
            else if (id == "size") FlSize(d);
            else if (id == "paper") { FlNextPaper(d); }
            else if (id == "speed") { FlSpeed(d); FlSay(FlipSpeeds[flSpeed] + " pages a second"); }
            else Sound.Play(Sfx.Bump);
            FlZone("tools"); return;
        }
        switch (id) {
            case "pen": flEraser = false; Sound.Play(Sfx.Select); FlZone("draw"); return;
            case "eraser": flEraser = true; Sound.Play(Sfx.Select); FlZone("draw"); return;
            case "ink": case "size": Sound.Play(Sfx.Select); if (!clicked) { FlZone("draw"); return; } FlInk(id == "ink" ? flInk + 1 : flInk); if (id == "size") FlSize(1); FlZone("tools"); return;
            case "onion": FlToggleOnion(); break;
            case "paper": FlNextPaper(1); break;
            case "speed": FlTogglePlay(); break;
            case "undo": FlUndoStep(); break;
            case "clear": FlClear(); break;
        }
        FlZone(clicked ? "draw" : "tools");
    }

    // ---------- showing a page ----------
    void FlShow(int i, bool all) {
        flIdx = Math.Max(0, Math.Min(flFrames.Count - 1, i));
        flBmp.WritePixels(new Int32Rect(0, 0, FW, FH), flFrames[flIdx], FW * 4, 0);
        if (all) {
            bool onion = flOnionOn && !flPlaying && flIdx > 0;
            flOnion.Visibility = onion ? Visibility.Visible : Visibility.Collapsed;
            if (onion) flOnionBmp.WritePixels(new Int32Rect(0, 0, FW, FH), flFrames[flIdx - 1], FW * 4, 0);
            FlStripFill();
        }
        flPageText.Text = "Page " + (flIdx + 1) + " of " + flFrames.Count;
        flPlayText.Text = flPlaying ? "Stop" : "Play";
        ((TextBlock)((StackPanel)flPlayBtn.Child).Children[0]).Text = flPlaying ? "" : "";
        flPlayBtn.Background = flPlaying ? AccentPill(0xD0) : GlassFill(0x22);
        flSpeedText.Text = FlipSpeeds[flSpeed] + " fps";
        flSaveBtn.Background = flChanged ? AccentPill(0x90) : GlassFill(0x22);
        FlMarkTools();
    }
    // every page, small, in a row; this one lifted; a + at the end for a new one
    void FlStripFill() {
        if (flStrip == null) return;
        flStrip.Children.Clear();
        Border mark = null;
        for (int i = 0; i <= flFrames.Count; i++) {
            int k = i; bool plus = i == flFrames.Count;
            var g = new Grid { Width = 96, Height = 72 };
            if (plus) {
                g.Children.Add(new Rectangle { Fill = GlassFill(0x10), RadiusX = 6, RadiusY = 6, Stroke = GlassRim(), StrokeDashArray = new DoubleCollection { 3, 3 }, StrokeThickness = 1.5 });
                g.Children.Add(new TextBlock { Text = "", FontFamily = Ui.Mdl, FontSize = 20, Foreground = Ui.Brush(Ui.Text), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center });
            } else {
                var wb = new WriteableBitmap(FW, FH, 96, 96, PixelFormats.Bgra32, null); wb.WritePixels(new Int32Rect(0, 0, FW, FH), flFrames[i], FW * 4, 0);
                g.Children.Add(new Rectangle { Fill = Ui.Brush(FlipPapers[flPaperIdx]), RadiusX = 6, RadiusY = 6 });
                g.Children.Add(new Image { Source = wb, Stretch = Stretch.Fill });
                g.Children.Add(new Border { CornerRadius = new CornerRadius(8), Background = new SolidColorBrush(Color.FromArgb(0xB0, 0, 0, 0)), Padding = new Thickness(6, 0, 6, 1), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(4),
                    Child = new TextBlock { Text = (i + 1).ToString(), FontSize = 10.5, FontFamily = Ui.Semi, Foreground = Brushes.White } });
            }
            bool on = !plus && i == flIdx, picked = flZone == "pages" && i == flPick;
            var b = new Border { Child = g, CornerRadius = new CornerRadius(9), Margin = new Thickness(5, on ? 0 : 8, 5, on ? 8 : 0), BorderThickness = new Thickness(3), Cursor = Cursors.Hand,
                BorderBrush = picked ? Ui.Brush(Ui.Text) : on ? Ui.Brush(Ui.Teal) : Brushes.Transparent,
                Effect = picked || on ? new DropShadowEffect { BlurRadius = 14, ShadowDepth = 0, Opacity = 0.7, Color = Ui.Col(Ui.Teal) } : null };
            b.MouseLeftButtonUp += (s, e) => { FlStop(); if (plus) FlNewPage(true); else { FlTurnTo(k); FlZone("draw"); } };
            flStrip.Children.Add(b);
            if (picked || (flZone != "pages" && on)) mark = b;
        }
        if (mark != null) { var m = mark; W.Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() => { try { m.BringIntoView(); } catch { } })); }
    }
    void FlPlaceCursor() {
        double r = Math.Max(2, FlipSizes[flSize] * FScale / 2.0 + 1) * (flEraser ? 1.6 : 1);
        flCursor.Width = flCursor.Height = r * 2;
        flCursor.Margin = new Thickness(flX * FScale - r, flY * FScale - r, 0, 0);
        flCursor.Stroke = flPaperIdx == 2 ? Brushes.White : Brushes.Black;
        flCursor.Fill = flEraser ? new SolidColorBrush(Color.FromArgb(0x50, 255, 255, 255)) : new SolidColorBrush((Color)ColorConverter.ConvertFromString(FlipInks[flInk])) { Opacity = 0.5 };
    }
    void FlInk(int i) {
        flInk = ((i % FlipInks.Length) + FlipInks.Length) % FlipInks.Length; flEraser = false;
        FlPlaceCursor(); if (flFrames.Count > 0) FlShow(flIdx, false);
        FlSay(FlipInkNames[flInk]);
    }
    void FlSize(int d) { flSize = Math.Max(0, Math.Min(FlipSizes.Length - 1, flSize + d)); FlPlaceCursor(); FlShow(flIdx, false); Sound.Play(Sfx.Move); FlSay("Size " + (flSize + 1) + " of " + FlipSizes.Length); }

    // ---------- drawing ----------
    static uint FlArgb(string hex) { var c = (Color)ColorConverter.ConvertFromString(hex); return 0xFF000000 | ((uint)c.R << 16) | ((uint)c.G << 8) | c.B; }
    void FlStartStroke() { FlStop(); flUndo.Add((uint[])flFrames[flIdx].Clone()); if (flUndo.Count > 50) flUndo.RemoveAt(0); flLastX = -1; flClearAsked = false; }
    // a dot of the pen at (x, y), and the line to it from the last one
    void FlDraw(double x, double y, bool erase) {
        var px = flFrames[flIdx]; uint c = erase ? 0 : FlArgb(FlipInks[flInk]);
        double r = FlipSizes[flSize] / 2.0;
        int steps = flLastX < 0 ? 1 : (int)Math.Ceiling(Math.Max(Math.Abs(x - flLastX), Math.Abs(y - flLastY)) * 2) + 1;
        for (int s = 0; s < steps; s++) {
            double t = steps == 1 ? 1 : s / (double)(steps - 1);
            double cx = flLastX < 0 ? x : flLastX + (x - flLastX) * t, cy = flLastY < 0 ? y : flLastY + (y - flLastY) * t;
            double rr = erase ? Math.Max(r * 1.6, 2.5) : r;
            for (int yy = (int)Math.Floor(cy - rr); yy <= (int)Math.Ceiling(cy + rr); yy++)
                for (int xx = (int)Math.Floor(cx - rr); xx <= (int)Math.Ceiling(cx + rr); xx++) {
                    if (xx < 0 || yy < 0 || xx >= FW || yy >= FH) continue;
                    double dx = xx + 0.5 - cx, dy = yy + 0.5 - cy;
                    if (rr <= 0.5 ? (Math.Abs(dx) <= 0.5 && Math.Abs(dy) <= 0.5) : dx * dx + dy * dy <= rr * rr) px[yy * FW + xx] = c;
                }
        }
        bool first = !flChanged;
        flLastX = x; flLastY = y; flChanged = true; flLeaveAsked = false;
        flBmp.WritePixels(new Int32Rect(0, 0, FW, FH), px, FW * 4, 0);
        if (first) flSaveBtn.Background = AccentPill(0x90);
    }
    void FlMouseAt(Point p, bool erase) { flX = Math.Max(0, Math.Min(FW - 1, p.X / FScale)); flY = Math.Max(0, Math.Min(FH - 1, p.Y / FScale)); FlPlaceCursor(); FlDraw(flX, flY, erase); }
    void FlUndoStep() {
        if (flUndo.Count == 0) { Sound.Play(Sfx.Bump); FlSay("Nothing to undo on this page."); return; }
        flFrames[flIdx] = flUndo[flUndo.Count - 1]; flUndo.RemoveAt(flUndo.Count - 1); flChanged = true; FlShow(flIdx, true); Sound.Play(Sfx.Back); FlSay("Undone.");
    }
    void FlClear() {
        if (!flClearAsked) { flClearAsked = true; FlSay("Clear this page? Press it again."); Sound.Play(Sfx.Bump); FlFillHints(); return; }
        flClearAsked = false; FlStartStroke(); flFrames[flIdx] = new uint[FW * FH]; flChanged = true; FlShow(flIdx, true); FlSay("Cleared. Undo brings it back."); Sound.Play(Sfx.Select);
    }

    // ---------- pages ----------
    // turning to another page: the book moves a little that way, as a page turns
    void FlTurnTo(int j) {
        if (j < 0 || j >= flFrames.Count) { Sound.Play(Sfx.Bump); return; }
        int d = Math.Sign(j - flIdx);
        flUndo.Clear(); FlShow(j, true); Sound.Play(Sfx.Move);
        if (d != 0) {
            var tt = (TranslateTransform)flBook.RenderTransform;
            tt.BeginAnimation(TranslateTransform.XProperty, Anim(0, 220, d * 36));
            flBook.BeginAnimation(UIElement.OpacityProperty, Anim(1, 220, 0.55));
        }
    }
    void FlStep(int d) { FlStop(); FlTurnTo(flIdx + d); }
    void FlNewPage(bool after) {
        FlStop(); if (flFrames.Count >= 300) { Sound.Play(Sfx.Bump); return; }
        int at = after ? flFrames.Count : flIdx + 1;
        flFrames.Insert(at, new uint[FW * FH]); flChanged = true; FlTurnTo(at); FlSay("A new page: page " + (at + 1) + ". The page before shows through.");
        FlZone("draw"); Sound.Play(Sfx.Select);
    }
    void FlCopyPage(int i) {
        FlStop(); if (flFrames.Count >= 300) { Sound.Play(Sfx.Bump); return; }
        flFrames.Insert(i + 1, (uint[])flFrames[i].Clone()); flChanged = true; flPick = i + 1; FlTurnTo(i + 1); FlSay("Page " + (i + 1) + " copied as page " + (i + 2) + ".");
        FlZone("pages"); Sound.Play(Sfx.Select);
    }
    void FlDeletePage(int i) {
        FlStop();
        if (!flDeleteAsked) { flDeleteAsked = true; FlSay("Take out page " + (i + 1) + "? Press Y again."); Sound.Play(Sfx.Bump); FlFillHints(); return; }
        flDeleteAsked = false;
        if (flFrames.Count == 1) flFrames[0] = new uint[FW * FH]; else flFrames.RemoveAt(i);
        flUndo.Clear(); flChanged = true; flPick = Math.Min(i, flFrames.Count - 1); FlShow(flPick, true); FlSay("Page " + (i + 1) + " taken out."); Sound.Play(Sfx.Back);
        FlZone("pages");
    }
    void FlToggleOnion() { flOnionOn = !flOnionOn; FlShow(flIdx, true); Sound.Play(Sfx.Select); FlSay(flOnionOn ? "See-through on: the page before shows faintly." : "See-through off."); }
    void FlNextPaper(int d) { flPaperIdx = ((flPaperIdx + d) % FlipPapers.Length + FlipPapers.Length) % FlipPapers.Length; FlApplyPaper(); flChanged = true; FlPlaceCursor(); FlShow(flIdx, true); Sound.Play(Sfx.Select); FlSay(FlipPaperNames[flPaperIdx] + " paper"); }
    void FlApplyPaper() { flPaper.Fill = Ui.Brush(FlipPapers[flPaperIdx]); flLines.Fill = FlLinesBrush(); }

    // ---------- playing ----------
    void FlTogglePlay() { if (flPlaying) FlStop(); else FlPlay(); }
    void FlPlay() {
        if (flFrames.Count < 2) { FlSay("Add a page or two first: the + after the pages, or down on the d-pad."); Sound.Play(Sfx.Bump); return; }
        flPlaying = true; flPlayAt = flIdx; flOnion.Visibility = Visibility.Collapsed;
        flPlayTimer.Interval = TimeSpan.FromMilliseconds(1000.0 / FlipSpeeds[flSpeed]); flPlayTimer.Start(); FlShow(flIdx, false); FlFillHints(); FlSay("Playing.");
    }
    void FlStop() { if (!flPlaying) return; flPlaying = false; flPlayTimer.Stop(); FlShow(flPlayAt, true); FlFillHints(); FlSay(""); }
    void FlSpeed(int d) { flSpeed = Math.Max(0, Math.Min(FlipSpeeds.Length - 1, flSpeed + d)); if (flPlaying) flPlayTimer.Interval = TimeSpan.FromMilliseconds(1000.0 / FlipSpeeds[flSpeed]); flChanged = true; FlShow(flPlaying ? flPlayAt : flIdx, false); Sound.Play(Sfx.Move); }

    // ---------- saving and opening ----------
    // <name>.flip.png: the frames side by side on one sheet, its paper and speed written in the picture's text
    // <name>.gif: the animation, to share
    void FlSave() {
        FlStop();
        try {
            Directory.CreateDirectory(FlipDir);
            if (flFile == null) flFile = Path.Combine(FlipDir, "Flip " + DateTime.Now.ToString("yyyy-MM-dd HH.mm.ss") + ".flip.png");
            int n = flFrames.Count;
            var sheet = new uint[FW * n * FH];
            for (int i = 0; i < n; i++) for (int y = 0; y < FH; y++) Array.Copy(flFrames[i], y * FW, sheet, y * FW * n + i * FW, FW);
            var bmp = BitmapSource.Create(FW * n, FH, 96, 96, PixelFormats.Bgra32, null, sheet, FW * n * 4);
            var meta = new BitmapMetadata("png");
            meta.SetQuery("/tEXt/{str=Description}", "flipbook;frames=" + n + ";speed=" + flSpeed + ";paper=" + flPaperIdx);
            using (var fs = File.Create(flFile)) { var enc = new PngBitmapEncoder(); enc.Frames.Add(BitmapFrame.Create(bmp, null, meta, null)); enc.Save(fs); }
            FlWriteGif(flFile.Replace(".flip.png", ".gif"));
            flChanged = false; flLeaveAsked = false;
            flTitle.Text = Path.GetFileName(flFile).Replace(".flip.png", "");
            FlSay("Saved, with a GIF beside it to share: Pictures\\Cove\\Flip book."); FlShow(flIdx, false);
            Sound.Play(Sfx.Select);
        } catch (Exception e) { FlSay("Couldn't save: " + e.Message); Sound.Play(Sfx.Bump); }
    }
    bool FlLoad(string file) {
        try {
            var dec = new PngBitmapDecoder(new Uri(file), BitmapCreateOptions.IgnoreImageCache | BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad);
            var fr = dec.Frames[0]; string desc = null;
            try { var m = fr.Metadata as BitmapMetadata; if (m != null) desc = m.GetQuery("/tEXt/{str=Description}") as string; } catch { }
            int n = Math.Max(1, fr.PixelWidth / FW);
            if (desc != null) foreach (var kv in desc.Split(';').Select(x => x.Split('=')).Where(x => x.Length == 2)) {
                int v; if (!int.TryParse(kv[1], out v)) continue;
                if (kv[0] == "speed") flSpeed = Math.Max(0, Math.Min(FlipSpeeds.Length - 1, v));
                if (kv[0] == "paper") flPaperIdx = Math.Max(0, Math.Min(FlipPapers.Length - 1, v));
            }
            var conv = new FormatConvertedBitmap(fr, PixelFormats.Bgra32, null, 0);
            var all = new uint[conv.PixelWidth * conv.PixelHeight]; conv.CopyPixels(all, conv.PixelWidth * 4, 0);
            int w = conv.PixelWidth;
            for (int i = 0; i < n; i++) {
                var px = new uint[FW * FH];
                for (int y = 0; y < Math.Min(FH, conv.PixelHeight); y++) Array.Copy(all, y * w + i * FW, px, y * FW, FW);
                flFrames.Add(px);
            }
            return true;
        } catch { flFrames.Clear(); return false; }
    }
    // an animated GIF that loops, each frame on the paper, at the flip book's speed. WPF's own GIF writer makes each
    // frame (in the flip book's few colours, so they stay exact); the frames are put together here with the delay
    // and the loop it leaves out.
    void FlWriteGif(string file) {
        uint paper = FlArgb(FlipPapers[flPaperIdx]);
        var cols = new List<Color> { (Color)ColorConverter.ConvertFromString(FlipPapers[flPaperIdx]) };
        foreach (var s in FlipInks) { var c = (Color)ColorConverter.ConvertFromString(s); if (!cols.Contains(c)) cols.Add(c); }
        var pal = new BitmapPalette(cols);
        int delay = (int)Math.Round(100.0 / FlipSpeeds[flSpeed]);   // hundredths of a second
        using (var outp = new BinaryWriter(File.Create(file))) {
            outp.Write(System.Text.Encoding.ASCII.GetBytes("GIF89a"));
            outp.Write((ushort)FW); outp.Write((ushort)FH); outp.Write((byte)0); outp.Write((byte)0); outp.Write((byte)0);   // no colour table of its own: each frame has one
            outp.Write(new byte[] { 0x21, 0xFF, 0x0B }); outp.Write(System.Text.Encoding.ASCII.GetBytes("NETSCAPE2.0")); outp.Write(new byte[] { 3, 1, 0, 0, 0 });   // loop forever
            foreach (var f in flFrames) {
                var px = new uint[FW * FH];
                for (int i = 0; i < px.Length; i++) px[i] = (f[i] >> 24) == 0 ? paper : f[i];
                var src = BitmapSource.Create(FW, FH, 96, 96, PixelFormats.Bgra32, null, px, FW * 4);
                var idx = new FormatConvertedBitmap(src, PixelFormats.Indexed8, pal, 0);
                byte[] one; using (var ms = new MemoryStream()) { var enc = new GifBitmapEncoder(); enc.Frames.Add(BitmapFrame.Create(idx)); enc.Save(ms); one = ms.ToArray(); }
                // the single frame's parts: its colour table (global there), its image
                int flags = one[10], p = 13; byte[] table = null;
                if ((flags & 0x80) != 0) { int size = 3 * (1 << ((flags & 7) + 1)); table = new byte[size]; Array.Copy(one, 13, table, 0, size); p += size; }
                while (p < one.Length && one[p] == 0x21) { p += 2; while (one[p] != 0) p += one[p] + 1; p++; }   // extensions it wrote: skipped
                if (p >= one.Length || one[p] != 0x2C) continue;
                outp.Write(new byte[] { 0x21, 0xF9, 4, 0 }); outp.Write((ushort)delay); outp.Write(new byte[] { 0, 0 });   // how long this frame shows
                byte packed = one[p + 9];
                if (table != null && (packed & 0x80) == 0) packed = (byte)(0x80 | (flags & 7));   // the colour table becomes this frame's own
                outp.Write(one, p, 9); outp.Write(packed);
                int q = p + 10;
                if ((one[p + 9] & 0x80) != 0) { int size = 3 * (1 << ((one[p + 9] & 7) + 1)); outp.Write(one, q, size); q += size; }
                else if (table != null) outp.Write(table);
                // the picture's data: the code size, then blocks up to the empty one
                int start = q; q++; while (one[q] != 0) q += one[q] + 1; q++;
                outp.Write(one, start, q - start);
            }
            outp.Write((byte)0x3B);
        }
    }

    // test: a ball rolling across six frames, with a line under it, saved (the -PadScript test hook)
    void FlDemo() {
        FlOpen(null); flSize = 2;
        for (int i = 0; i < 6; i++) {
            if (i > 0) FlNewPage(false);
            FlStartStroke(); FlInk(0);
            for (double x = 10; x < 246; x += 1) FlDraw(x, 170, false);
            flLastX = -1; FlInk(1); double cx = 40 + i * 36, cy = 150 - Math.Abs(Math.Sin(i * 0.9)) * 60;
            for (double a = 0; a <= Math.PI * 2 + 0.1; a += 0.05) FlDraw(cx + Math.Cos(a) * 16, cy + Math.Sin(a) * 16, false);
            flLastX = -1;
        }
        FlSave();
        FlShow(2, true);
    }

    // ---------- controller (every tick: the stick moves the pen smoothly) and keyboard ----------
    void FlipTick(Pad.State st, int b) {
        int pressed = b & ~flPrevBits; flPrevBits = b;
        if (flZone == "draw") {
            bool draw = (b & Pad.A) != 0, rub = (b & Pad.X) != 0;
            bool erase = rub || (flEraser && draw);
            if ((pressed & (Pad.A | Pad.X)) != 0) { FlStartStroke(); FlDraw(flX, flY, erase); }
            if (!draw && !rub) flLastX = -1;
            // the stick: faster the further it's pushed (a small dead zone)
            double lx = st.LX / 32768.0, ly = -st.LY / 32768.0, mag = Math.Sqrt(lx * lx + ly * ly);
            if (mag > 0.18) {
                double k = (mag - 0.18) / 0.82; k = k * k * 3.2 + 0.25;
                flX = Math.Max(0, Math.Min(FW - 1, flX + lx / mag * k)); flY = Math.Max(0, Math.Min(FH - 1, flY + ly / mag * k));
                FlPlaceCursor();
                if (draw || rub) FlDraw(flX, flY, erase);
            }
        }
        if (pressed == 0) return;
        padUsed = true;
        if (flZone == "tools") {
            if ((pressed & Pad.Up) != 0) { flTool = Math.Max(0, flTool - 1); Sound.Play(Sfx.Move); FlZone("tools"); }
            else if ((pressed & Pad.Down) != 0) { flTool = Math.Min(FlipTools.Length - 1, flTool + 1); Sound.Play(Sfx.Move); FlZone("tools"); }
            else if ((pressed & (Pad.Left | Pad.LB)) != 0) FlUseTool(-1, false);
            else if ((pressed & (Pad.Right | Pad.RB)) != 0) FlUseTool(1, false);
            else if ((pressed & Pad.A) != 0) FlUseTool(0, false);
            else if ((pressed & (Pad.B | Pad.Y)) != 0) { Sound.Play(Sfx.Back); FlZone("draw"); }
            return;
        }
        if (flZone == "pages") {
            if ((pressed & (Pad.Left | Pad.LB)) != 0) { if (flPick > 0) { flPick--; flDeleteAsked = false; Sound.Play(Sfx.Move); FlZone("pages"); } else Sound.Play(Sfx.Bump); }
            else if ((pressed & (Pad.Right | Pad.RB)) != 0) { if (flPick < flFrames.Count) { flPick++; flDeleteAsked = false; Sound.Play(Sfx.Move); FlZone("pages"); } else Sound.Play(Sfx.Bump); }
            else if ((pressed & Pad.A) != 0) { if (flPick >= flFrames.Count) FlNewPage(true); else { FlTurnTo(flPick); FlZone("draw"); } }
            else if ((pressed & Pad.X) != 0 && flPick < flFrames.Count) FlCopyPage(flPick);
            else if ((pressed & Pad.Y) != 0 && flPick < flFrames.Count) FlDeletePage(flPick);
            else if ((pressed & (Pad.B | Pad.Up)) != 0) { Sound.Play(Sfx.Back); flDeleteAsked = false; FlZone("draw"); }
            else if ((pressed & Pad.RT) != 0) FlTogglePlay();
            return;
        }
        // drawing
        if ((pressed & Pad.B) != 0) { FlLeave(); return; }
        if ((pressed & Pad.Start) != 0) { FlSave(); return; }
        if ((pressed & Pad.LB) != 0) FlStep(-1);
        if ((pressed & Pad.RB) != 0) FlStep(1);
        if ((pressed & Pad.LT) != 0) FlUndoStep();
        if ((pressed & Pad.RT) != 0) FlTogglePlay();
        if ((pressed & (Pad.Y | Pad.Left)) != 0) { Sound.Play(Sfx.Open); FlZone("tools"); }
        if ((pressed & Pad.Down) != 0) { Sound.Play(Sfx.Open); FlZone("pages"); }
    }
    bool FlipKey(Key k) {
        bool ctrl = Keyboard.Modifiers == ModifierKeys.Control;
        if (ctrl && k == Key.Z) { FlUndoStep(); return true; }
        if (ctrl && k == Key.S) { FlSave(); return true; }
        switch (k) {
            case Key.Escape: if (flZone != "draw") FlZone("draw"); else FlLeave(); return true;
            case Key.Left: case Key.PageUp: FlStep(-1); return true;
            case Key.Right: case Key.PageDown: FlStep(1); return true;
            case Key.Space: FlTogglePlay(); return true;
            case Key.N: FlNewPage(false); return true;
            case Key.C: FlCopyPage(flIdx); FlZone("draw"); return true;
            case Key.E: flEraser = !flEraser; FlPlaceCursor(); FlMarkTools(); FlFillHints(); return true;
            case Key.Q: FlInk(flInk + 1); return true;
            case Key.OemPlus: case Key.Add: FlSize(1); return true;
            case Key.OemMinus: case Key.Subtract: FlSize(-1); return true;
            case Key.O: FlToggleOnion(); return true;
            case Key.Delete: FlClear(); return true;
            default: return false;
        }
    }
}
}
