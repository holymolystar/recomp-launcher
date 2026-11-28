// Your Steam account on this PC: its Steam id, for the achievements Steam's Web API gives (Achievements.cs, with the
// key in Settings > Steam achievements). It's the account that used Steam on this PC last (userdata\<account id>).
// (The launcher's own friends are in FriendList.cs.)
using System;
using System.Linq;
using System.Text.RegularExpressions;

namespace RecompLauncher {

static class SteamFriends {
    // the Steam id (64 bit) of the account that used Steam on this PC last
    public static string MyId() {
        try {
            var d = new System.IO.DirectoryInfo(System.IO.Path.Combine(SteamGames.Root, "userdata"));
            if (!d.Exists) return null;
            var best = d.GetDirectories().Where(x => Regex.IsMatch(x.Name, "^\\d+$") && x.Name != "0")
                .OrderByDescending(x => { var f = new System.IO.FileInfo(System.IO.Path.Combine(x.FullName, @"config\localconfig.vdf")); return f.Exists ? f.LastWriteTimeUtc : DateTime.MinValue; }).FirstOrDefault();
            return best != null ? (76561197960265728L + long.Parse(best.Name)).ToString() : null;
        } catch { return null; }
    }
}
}
