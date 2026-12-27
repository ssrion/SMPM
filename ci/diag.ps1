Add-Type -ReferencedAssemblies System.Net.Http,System.Net.Primitives,System.Threading,System.Threading.Thread,System.Collections,System.Net.NetworkInformation,System.Linq,System.Console,System.Runtime @"
using System; using System.Net.Http; using System.Threading; using System.Diagnostics; using System.Net.NetworkInformation; using System.Linq;
public static class D {
  static long got; static volatile bool stop;
  public static void Steady() { Run("https://static.rust-lang.org/dist/rust-1.88.0-x86_64-pc-windows-msvc.msi", 2048, 1000, 30); }
  public static void Run(string url, int capKBps, int stepMs, int steps) {
    got = 0; stop = false;
    var t = new Thread(() => { try {
      var c = new HttpClient(); var s = c.GetAsync(url, HttpCompletionOption.ResponseHeadersRead).Result.Content.ReadAsStreamAsync().Result;
      var b = new byte[16384]; var w = Stopwatch.StartNew(); long n = 0;
      while (!stop) { int r = s.Read(b, 0, b.Length); if (r <= 0) break; n += r; Interlocked.Add(ref got, r);
        if (capKBps > 0) { double ahead = n / 1024.0 / capKBps - w.Elapsed.TotalSeconds; if (ahead > 0.005) Thread.Sleep((int)(ahead * 1000)); } }
    } catch (Exception e) { Console.WriteLine(e.Message); } });
    t.IsBackground = true; t.Start(); Thread.Sleep(2500);
    var nic = NetworkInterface.GetAllNetworkInterfaces().Where(x => x.OperationalStatus == OperationalStatus.Up && (x.Name.StartsWith("Ethernet"))).GroupBy(x => x.Name).Select(g => g.First()).ToArray();
    Console.WriteLine("ms    app KB  | " + string.Join(" | ", nic.Select(x => x.Name)));
    var sw = Stopwatch.StartNew(); long p = Interlocked.Read(ref got); var q = nic.Select(x => x.GetIPStatistics().BytesReceived).ToArray();
    for (int i = 1; i <= steps; i++) {
      while (sw.ElapsedMilliseconds < i * stepMs) Thread.Sleep(5);
      long g = Interlocked.Read(ref got); var v = nic.Select(x => x.GetIPStatistics().BytesReceived).ToArray();
      Console.WriteLine("{0,5} {1,6}  | {2}", sw.ElapsedMilliseconds, (g - p) / 1024, string.Join(" | ", v.Select((x, k) => ((x - q[k]) / 1024).ToString().PadLeft(7))));
      p = g; q = v;
    }
    stop = true; Thread.Sleep(300);
  }
}
"@
$url = "https://static.rust-lang.org/dist/rust-1.88.0-x86_64-pc-windows-msvc.msi"
$bg = [Threading.Thread]::new([Threading.ThreadStart][Delegate]::CreateDelegate([Threading.ThreadStart], [D].GetMethod("Steady")))
$bg.IsBackground = $true; $bg.Start(); Start-Sleep 3
./ci/smoke-test.ps1 -Out diag-smoke
