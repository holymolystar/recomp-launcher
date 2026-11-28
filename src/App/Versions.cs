// Going back to an older version: the game page's Versions lists every release of the game that has its download
// (test versions too when they're switched on), newest first, with the one installed marked. A picks one, and the
// launcher installs that release over the game the way an update does (your saves are backed up first, as always).
// The next check for updates offers the newest one again, so going forward is the usual Update.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;

namespace RecompLauncher {

partial class Shell {
    ListPage verPage; List<Release> verList; string verFor, verNote;
    bool CanPickVersion(Game g) { return g != null && g.Repo != null && !g.ByStore && g.App == null && g.Builds == null && g.Inst != null; }
    void OpenVersions(Game g) {
        if (!CanPickVersion(g)) return;
        if (verPage == null) {
            verPage = MakeListPage("VerPage", "VERSIONS", "", 600, null);
            verPage.Fill = FillVersions;
        }
        if (verFor != g.Id) { verList = null; verFor = g.Id; }
        verNote = verList == null ? "Looking for its releases..." : null;
        OpenListPage(verPage);
        if (verList != null) return;
        string token = Settings.Get("GitHubToken");
        ThreadPool.QueueUserWorkItem(_ => {
            List<Release> l = null; string err = null;
            try { l = Engine.FetchVersions(g, token); } catch (Exception e) { err = "Couldn't get its releases: " + e.Message; }
            W.Dispatcher.BeginInvoke(new Action(() => {
                if (verFor != g.Id) return;
                verList = l; verNote = err;
                if (ListPageOpen && lpOpen == verPage) FillVersions();
            }));
        });
    }
    void FillVersions() {
        var g = Games.FirstOrDefault(x => x.Id == verFor); if (g == null) return;
        verPage.Title.Text = g.Name;
        string now = g.Inst != null ? g.Inst.Tag ?? g.Inst.Version : null;
        verPage.Sub.Text = verNote ?? "Pick a version to go back to it (or forward). Your saves are backed up first, as with every update.";
        var rows = new List<ListRow>();
        foreach (var r in verList ?? new List<Release>()) {
            var rel = r;
            bool here = now != null && (string.Equals(r.Tag, now, StringComparison.OrdinalIgnoreCase) || string.Equals(r.Tag.TrimStart('v', 'V'), now.TrimStart('v', 'V'), StringComparison.OrdinalIgnoreCase));
            DateTime d; string date = DateTime.TryParse(r.Date, out d) ? d.ToString("d MMM yyyy") : "";
            rows.Add(new ListRow { Glyph = here ? "" : "", C1 = here ? "#3FB8A0" : "#5b6670", C2 = here ? "#D9B45A" : "#8a959e", Title = r.Tag + (here ? "   (installed)" : ""),
                Text = date + (r.Size > 0 ? "   •   " + Gb((long)r.Size) : ""), Bold = here, Dim = false,
                Do = here ? (Action)null : () => InstallVersion(g, rel) });
        }
        FillRows(verPage, rows, verList == null ? "" : "No releases with a download for Windows.");
    }
    void InstallVersion(Game g, Release r) {
        if (running) { SetStep("Wait for the update that's running to finish first.", Ui.Gold); return; }
        if (Engine.IsRunning(g)) { SetStep("Close " + g.Name + " first.", Ui.Gold); return; }
        CloseListPage();
        // this release in the newest one's place for the job; the next check puts the newest back
        g.Latest = new Release { Tag = r.Tag, Notes = r.Notes, Date = r.Date, Url = r.Url, Sha = r.Sha, Size = r.Size };
        SetStep(g.Name + ": installing " + r.Tag + " over " + (g.Inst != null ? g.Inst.Label : "it") + ".", Ui.Teal);
        TryAction("Installing " + g.Name + " " + r.Tag, () => RunJobs(new List<Job> { new Job { G = g, Kind = "update" } }));
    }
}
}
