// Music on a game's page: while a game's page is open, the home music gives way to a tune of that game's own, and
// comes back when you leave the page. The tune is your own when there's a music file named after the game in the
// music folder next to the launcher (music\totk.mp3, .wav, .wma or .m4a); else the launcher writes one for the game,
// from the same soft instruments as the home music. It's always the same tune for the same game: its key, tempo,
// chords and melody come from the game's id, and its mood from the game (major or minor from its colours, a brighter,
// chippier sound for the older consoles). None of it is the game's own music.
// Settings > Sound > Music on game pages turns it off.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows.Media;

namespace RecompLauncher {

partial class Shell {
    static readonly string[] OwnMusicKinds = { ".mp3", ".m4a", ".wma", ".wav" };
    // the music for the page shown now ("game-<id>"), or null to keep the home music
    string GameMusicStyle() {
        if (Settings.Get("GameMusic") == "off" || view != View.Home || homePage != "game" || sel == null || sel.App != null) return null;
        return "game-" + sel.Id;
    }
    // a music file of your own for the game: music\<id>.mp3 (or .m4a, .wma, .wav)
    static string OwnGameMusic(string id) {
        string dir = Path.Combine(Paths.Root, "music");
        foreach (var ext in OwnMusicKinds) { string f = Path.Combine(dir, id + ext); if (File.Exists(f)) return f; }
        return null;
    }

    // ---------- a game's own tune ----------
    static uint StableHash(string s) { uint h = 2166136261; foreach (char c in s ?? "") { h ^= c; h *= 16777619; } return h; }
    static readonly HashSet<string> Retro = new HashSet<string> { "NES", "SNES", "N64", "Game Boy", "GBC", "GBA", "Genesis", "PS1", "NDS" };
    static double[] TuneGame(string id) {
        var g = Catalog.Games.FirstOrDefault(x => x.Id == id);
        var rnd = new Random((int)StableHash(id));
        // its mood: minor for cool, dark colours (blues, purples), major for warm or bright ones
        bool minor = false;
        try {
            var c = (Color)ColorConverter.ConvertFromString(g != null && g.Accent != null ? g.Accent : "#3fb8a0");
            double r = c.R / 255.0, gg = c.G / 255.0, b = c.B / 255.0, max = Math.Max(r, Math.Max(gg, b)), min = Math.Min(r, Math.Min(gg, b));
            double hue = max == min ? 0 : max == r ? 60 * (((gg - b) / (max - min) + 6) % 6) : max == gg ? 60 * ((b - r) / (max - min) + 2) : 60 * ((r - gg) / (max - min) + 4);
            minor = (hue > 190 && hue < 300) || max < 0.35;
        } catch { }
        bool retro = g != null && g.Platform != null && Retro.Contains(g.Platform);
        double bpm = 80 + rnd.Next(0, 9) * 4, beat = 60 / bpm;
        int root = 57 + rnd.Next(0, 8);   // A3 to E4
        // chords as scale degrees, four bars, played twice
        int[][] majors = { new[] { 0, 4, 5, 3 }, new[] { 0, 5, 3, 4 }, new[] { 5, 3, 0, 4 }, new[] { 0, 3, 5, 4 }, new[] { 0, 2, 3, 4 } };
        int[][] minors = { new[] { 0, 5, 2, 6 }, new[] { 0, 3, 5, 4 }, new[] { 0, 6, 5, 6 }, new[] { 0, 2, 6, 3 } };
        var prog = minor ? minors[rnd.Next(minors.Length)] : majors[rnd.Next(majors.Length)];
        int[] scale = minor ? new[] { 0, 2, 3, 5, 7, 8, 10 } : new[] { 0, 2, 4, 5, 7, 9, 11 };
        Func<int, int> note = deg => root + scale[((deg % 7) + 7) % 7] + 12 * (int)Math.Floor(deg / 7.0);
        Func<int, int[]> chord = deg => new[] { note(deg), note(deg + 2), note(deg + 4), note(deg + 6) };
        // the melody: a two-bar idea, played, moved up a step, played again, and brought home to the key's own note
        var idea = new List<double[]>();   // (beat in the two bars, scale step, length)
        double at = 0; int step = 4 + rnd.Next(0, 3);
        while (at < 8) {
            double len = new[] { 0.5, 1, 1, 1, 1.5, 2 }[rnd.Next(6)]; if (at + len > 8) len = 8 - at;
            if (rnd.NextDouble() < 0.18 && at > 0) { at += len; continue; }   // a rest
            step += new[] { -2, -1, -1, 1, 1, 2, 0 }[rnd.Next(7)]; step = Math.Max(2, Math.Min(9, step));
            idea.Add(new[] { at, step, len }); at += len;
        }
        int bars = 8, beats = bars * 4, n = (int)(beats * beat * MRate);
        var mix = new double[n];
        double harm = retro ? 0.65 : 0.3, padAmp = retro ? 0.03 : 0.045;
        for (int bar = 0; bar < bars; bar++) {
            var ch = chord(prog[bar % 4]); double t0 = bar * 4 * beat;
            foreach (int m in ch) Tone(mix, t0, beat * 4.3, Freq(m), padAmp, retro ? 0.05 : 0.5, retro ? 0.6 : 1.2, retro ? 0.4 : 0.0, 0.003);
            Tone(mix, t0, beat * 1.8, Freq(ch[0] - 12), 0.09, 0.02, 0.6, 0.15, 0);
            Tone(mix, t0 + 2 * beat, beat * 1.8, Freq(ch[2] - 12), 0.07, 0.02, 0.6, 0.15, 0);
            for (int k = 0; k < 8; k++) Tone(mix, t0 + k * beat / 2, beat * 1.1, Freq(ch[new[] { 0, 1, 2, 3, 2, 1, 2, 3 }[k]] + 12), retro ? 0.03 : 0.025, 0.005, retro ? 0.25 : 0.45, harm, 0);
        }
        for (int part = 0; part < 4; part++) {
            int shift = part == 1 ? 1 : 0; double t0 = part * 8 * beat;
            foreach (var nt in idea) {
                int s = (int)nt[1] + shift;
                // the last part ends on the key's own note
                if (part == 3 && nt == idea[idea.Count - 1]) s = 7;
                Tone(mix, t0 + nt[0] * beat, nt[2] * beat * 1.15, Freq(note(s) + 12), retro ? 0.06 : 0.075, 0.008, retro ? 0.5 : 1.0, harm, retro ? 0 : 0.004);
            }
        }
        return mix;
    }
}
}
