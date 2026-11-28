// The screensaver's slideshow (the screensaver itself is in Extras.cs): when the Album has screenshots, they show
// one after another, full screen, each slowly drawing closer and fading into the next, with the game's name; the
// clock stays in a corner. Without screenshots it's the drifting lights as before.
// Settings > Display > Screensaver: Your screenshots (or Lights).
using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace RecompLauncher {

partial class Shell {
    Grid saverShow; Image[] saverPics; TextBlock saverCaption; DispatcherTimer saverNext; List<Tuple<string, string>> saverList; int saverAt, saverFront;
    bool SaverPictures { get { return Settings.Get("SaverPictures") != "off"; } }
    // called as the screensaver shows: the slideshow when there are screenshots (true), else nothing (false)
    bool StartSaverShow() {
        if (!SaverPictures) return false;
        try { saverList = Album.All(); } catch { saverList = null; }
        if (saverList == null || saverList.Count == 0) { if (saverShow != null) saverShow.Visibility = Visibility.Collapsed; return false; }
        if (saverShow == null) {
            saverShow = new Grid { ClipToBounds = true, Background = Brushes.Black };
            saverPics = new Image[2];
            for (int i = 0; i < 2; i++) {
                saverPics[i] = new Image { Stretch = Stretch.UniformToFill, Opacity = 0, RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = new ScaleTransform(1, 1) };
                RenderOptions.SetBitmapScalingMode(saverPics[i], BitmapScalingMode.HighQuality);
                saverShow.Children.Add(saverPics[i]);
            }
            // a shade at the bottom for the words
            var shade = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
            shade.GradientStops.Add(new GradientStop(Color.FromArgb(0, 0, 0, 0), 0.6)); shade.GradientStops.Add(new GradientStop(Color.FromArgb(0xB0, 0, 0, 0), 1)); shade.Freeze();
            saverShow.Children.Add(new System.Windows.Shapes.Rectangle { Fill = shade });
            saverCaption = new TextBlock { FontSize = 26, FontFamily = Ui.Semi, Foreground = new SolidColorBrush(Color.FromArgb(0xE0, 255, 255, 255)), Margin = new Thickness(60, 0, 0, 52),
                HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Bottom };
            saverShow.Children.Add(saverCaption);
            saver.Children.Insert(0, saverShow);
            saverNext = new DispatcherTimer { Interval = TimeSpan.FromSeconds(9) };
            saverNext.Tick += (s, e) => SaverPicture();
        }
        saverShow.Visibility = Visibility.Visible;
        // the clock moves to the bottom right corner, smaller
        var clock = (FrameworkElement)saverClock.Parent;
        clock.HorizontalAlignment = HorizontalAlignment.Right; clock.VerticalAlignment = VerticalAlignment.Bottom; clock.Margin = new Thickness(0, 0, 60, 44);
        saverClock.FontSize = 54;
        saverAt = new Random().Next(saverList.Count);
        SaverPicture();
        saverNext.Start();
        return true;
    }
    void SaverPicture() {
        if (saverList == null || saverList.Count == 0) return;
        var item = saverList[saverAt % saverList.Count]; saverAt++;
        BitmapImage bmp;
        try {
            bmp = new BitmapImage(); bmp.BeginInit(); bmp.UriSource = new Uri(item.Item1); bmp.CacheOption = BitmapCacheOption.OnLoad; bmp.DecodePixelWidth = 1920; bmp.EndInit(); bmp.Freeze();
        } catch { return; }
        int next = 1 - saverFront; var img = saverPics[next];
        img.Source = bmp;
        // fade the new one in over the old, while it slowly draws closer
        var st = (ScaleTransform)img.RenderTransform;
        var zoom = new DoubleAnimation(1.0, 1.08, TimeSpan.FromSeconds(11));
        st.BeginAnimation(ScaleTransform.ScaleXProperty, zoom); st.BeginAnimation(ScaleTransform.ScaleYProperty, zoom);
        Panel.SetZIndex(img, 1); Panel.SetZIndex(saverPics[saverFront], 0);
        img.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromSeconds(1.6)));
        var old = saverPics[saverFront];
        old.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(1, 0, TimeSpan.FromSeconds(1.6)) { BeginTime = TimeSpan.FromSeconds(1.2) });
        saverFront = next;
        saverCaption.Text = item.Item2;
    }
    void StopSaverShow() {
        if (saverNext != null) saverNext.Stop();
        if (saverShow != null) saverShow.Visibility = Visibility.Collapsed;
        if (saverClock != null) {
            var clock = (FrameworkElement)saverClock.Parent;
            clock.HorizontalAlignment = HorizontalAlignment.Center; clock.VerticalAlignment = VerticalAlignment.Center; clock.Margin = new Thickness(0);
            saverClock.FontSize = 110;
        }
    }
}
}
