// The seasons on Home, as on a console that dresses up for the time of year: something drifts down over Home
// (behind the games), and in winter and at Halloween the interface sounds get a little extra.
//   winter      1 December to 6 January    snow; a sleigh bell in the open and pick sounds
//   new year    31 December and 1 January  confetti
//   spring      March to May               pink blossom petals
//   summer      July and August            fireflies
//   autumn      October and November       falling leaves
//   halloween   25 to 31 October           leaves in orange and purple; a low, spooky note when something opens
// Settings > Theme > Seasons on Home turns it off. With less motion (Settings > Display) the things stay still.
using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Shapes;

namespace RecompLauncher {

static class Season {
    // the season now, or null when it's switched off (or a test date: -Season winter)
    public static string Test;
    public static string Now {
        get {
            if (Test != null) return Test;
            if (Settings.Get("Seasons") == "off") return null;
            var d = DateTime.Now; int m = d.Month, day = d.Day;
            if ((m == 12 && day == 31) || (m == 1 && day == 1)) return "newyear";
            if (m == 12 || (m == 1 && day <= 6)) return "winter";
            if (m == 10 && day >= 25) return "halloween";
            if (m == 10 || m == 11) return "autumn";
            if (m >= 3 && m <= 5) return "spring";
            if (m == 7 || m == 8) return "summer";
            return null;
        }
    }
    // the seasonal extra in an interface sound (Sfx.cs)
    public static void Dress(Sfx s, float[] b) {
        string now = Now; if (now == null || b == null) return;
        if (now == "winter" && (s == Sfx.Open || s == Sfx.Select)) {
            // a sleigh bell: a quick shimmer of high, slightly detuned bells
            foreach (var n in new[] { new[] { 0, 3520 }, new[] { 18, 3730 }, new[] { 36, 3322 }, new[] { 54, 3951 } }) Sound.Bell(b, n[0], n[1], 0.07, 60, 0.6);
        }
        if (now == "halloween" && s == Sfx.Open) { Sound.Bell(b, 0, 98, 0.18, 260, 0.05); Sound.Bell(b, 40, 103.8, 0.12, 260, 0.05); }
    }
}

partial class Shell {
    Canvas seasonLayer;
    // the seasonal things drifting over Home, behind the games
    void BuildSeason() {
        string now = Season.Now;
        if (now == null || homeLayer == null || seasonLayer != null) return;
        seasonLayer = new Canvas { IsHitTestVisible = false, ClipToBounds = true };
        Grid.SetRowSpan(seasonLayer, 7);
        homeLayer.Children.Insert(Math.Min(homeLayer.Children.Count, StyleId == "glow" ? 2 : 1), seasonLayer);
        seasonLayer.SizeChanged += (s, e) => { if (e.PreviousSize.Width < 10 && e.NewSize.Width > 10) FillSeason(now); };
    }
    void FillSeason(string now) {
        seasonLayer.Children.Clear();
        var rnd = new Random();
        double w = seasonLayer.ActualWidth, h = seasonLayer.ActualHeight;
        int count = now == "summer" ? 26 : now == "newyear" ? 70 : 48;
        bool calm = Settings.Get("Motion") == "reduced";
        for (int i = 0; i < count; i++) {
            Shape p; double size;
            if (now == "winter") { size = 3 + rnd.NextDouble() * 6; p = new Ellipse { Width = size, Height = size, Fill = new SolidColorBrush(Color.FromArgb((byte)rnd.Next(140, 230), 255, 255, 255)) }; }
            else if (now == "spring") { size = 8 + rnd.NextDouble() * 8; p = new Ellipse { Width = size, Height = size * 0.6, Fill = new SolidColorBrush(Color.FromArgb(200, 255, (byte)rnd.Next(170, 205), (byte)rnd.Next(200, 225))) }; }
            else if (now == "summer") { size = 4 + rnd.NextDouble() * 3; p = new Ellipse { Width = size, Height = size, Fill = new SolidColorBrush(Color.FromRgb(255, 236, 140)), Effect = new DropShadowEffect { Color = Color.FromRgb(255, 220, 90), BlurRadius = 14, ShadowDepth = 0, Opacity = 1 } }; }
            else if (now == "newyear") { size = 6 + rnd.NextDouble() * 6; string[] c = { "#ff6ec7", "#ffc94d", "#6fb4ff", "#7fe3d6", "#c49cff", "#ff8a1c" }; p = new Rectangle { Width = size, Height = size * 0.45, Fill = Ui.Brush(c[rnd.Next(c.Length)]) }; }
            else {   // autumn, halloween: leaves
                size = 10 + rnd.NextDouble() * 10;
                string[] c = now == "halloween" ? new[] { "#ff8a1c", "#c24d00", "#7b4ce0", "#3d1f6e" } : new[] { "#c24d00", "#e8a51c", "#9c5a3c", "#d8323c" };
                p = new Path { Data = Geometry.Parse("M 0,5 C 3,0 8,0 10,5 C 8,10 3,10 0,5 Z"), Stretch = Stretch.Fill, Width = size, Height = size * 0.6, Fill = Ui.Brush(c[rnd.Next(c.Length)]), Opacity = 0.85 };
            }
            p.RenderTransformOrigin = new Point(0.5, 0.5);
            var tg = new TransformGroup(); var rot = new RotateTransform(rnd.Next(360)); tg.Children.Add(rot); p.RenderTransform = tg;
            double x = rnd.NextDouble() * w;
            Canvas.SetLeft(p, x); Canvas.SetTop(p, rnd.NextDouble() * h);
            seasonLayer.Children.Add(p);
            if (calm) continue;
            if (now == "summer") {
                // fireflies wander and glow on and off
                var fx = new DoubleAnimation(x - 60, x + 60, TimeSpan.FromSeconds(6 + rnd.Next(8))) { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase() };
                var fy = new DoubleAnimation(h * 0.3 + rnd.NextDouble() * h * 0.6, h * 0.2 + rnd.NextDouble() * h * 0.7, TimeSpan.FromSeconds(7 + rnd.Next(9))) { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase() };
                var glow = new DoubleAnimation(0.1, 1, TimeSpan.FromSeconds(1.5 + rnd.NextDouble() * 2)) { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, BeginTime = TimeSpan.FromSeconds(rnd.NextDouble() * 3) };
                p.BeginAnimation(Canvas.LeftProperty, fx); p.BeginAnimation(Canvas.TopProperty, fy); p.BeginAnimation(UIElement.OpacityProperty, glow);
                continue;
            }
            // the rest fall: slow and steady, swaying from side to side, each starting somewhere along its way
            double secs = (now == "winter" ? 14 : now == "newyear" ? 9 : 16) + rnd.NextDouble() * 10;
            var fall = new DoubleAnimation(-30, h + 30, TimeSpan.FromSeconds(secs)) { RepeatBehavior = RepeatBehavior.Forever, BeginTime = TimeSpan.FromSeconds(-rnd.NextDouble() * secs) };
            var sway = new DoubleAnimation(x - 30 - rnd.Next(30), x + 30 + rnd.Next(30), TimeSpan.FromSeconds(3 + rnd.NextDouble() * 3)) { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase() };
            p.BeginAnimation(Canvas.TopProperty, fall); p.BeginAnimation(Canvas.LeftProperty, sway);
            if (now != "winter") rot.BeginAnimation(RotateTransform.AngleProperty, new DoubleAnimation(0, rnd.Next(2) == 0 ? 360 : -360, TimeSpan.FromSeconds(4 + rnd.NextDouble() * 6)) { RepeatBehavior = RepeatBehavior.Forever });
        }
    }
}
}
