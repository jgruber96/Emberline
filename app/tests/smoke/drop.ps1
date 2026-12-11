<#
  Drops files on a window as a person would from Explorer: an OLE drag of
  the files, begun in a small window of this script's own over the target,
  and carried by the mouse to the target's middle, where the button is let
  go. For the smoke test (launch.mjs), which cannot drop a file any other
  way: the debugger hands a drag to the page itself, behind the system's
  drop handling, which is what is to be tested.

  It moves the mouse, for about two seconds, and puts it back where it was.
  The target is made topmost meanwhile, and nothing is dropped unless every
  point the drag passes over belongs to the target or to this script's own
  window: a file is never let go over anything else.

  Prints one line of JSON: { "dropped": true, "effect": ... } once the drop
  is done, or { "dropped": false, "why": ... }.

  Run with Windows PowerShell (powershell.exe), whose thread is the
  single-threaded apartment an OLE drag needs.
#>
param(
  [Parameter(Mandatory)] [int] $ProcessId,
  [Parameter(Mandatory)] [string[]] $Path
)

$ErrorActionPreference = 'Stop'

Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

public static class SmokeDrop {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }

  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT point);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
  [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);

  const uint GA_ROOT = 2;
  const uint SWP_NOSIZE = 0x1, SWP_NOMOVE = 0x2, SWP_NOACTIVATE = 0x10;
  static readonly IntPtr HWND_TOPMOST = new IntPtr(-1), HWND_NOTOPMOST = new IntPtr(-2);
  const uint LEFTDOWN = 0x2, LEFTUP = 0x4, MOVE = 0x1;

  /** Whether this script holds the mouse button down. */
  static volatile bool held;

  static IntPtr RootAt(int x, int y) {
    POINT point; point.X = x; point.Y = y;
    return GetAncestor(WindowFromPoint(point), GA_ROOT);
  }

  static void MoveTo(int x, int y) {
    SetCursorPos(x, y);
    // A move as input, too, so the drag's own loop hears it.
    mouse_event(MOVE, 0, 0, 0, UIntPtr.Zero);
  }

  public static string Drop(IntPtr target, string[] paths) {
    SetProcessDPIAware();
    if (target == IntPtr.Zero) return Refused("the app has no window");
    if (IsIconic(target)) return Refused("the app's window is minimized");
    RECT rect;
    if (!GetWindowRect(target, out rect)) return Refused("the app's window cannot be measured");
    int width = rect.Right - rect.Left, height = rect.Bottom - rect.Top;
    if (width < 200 || height < 200) return Refused("the app's window is too small to drop on");

    // From a little way in from the window's left edge to its middle,
    // below the title bar.
    int fromX = rect.Left + 60, fromY = rect.Top + height / 2;
    int toX = rect.Left + width / 2, toY = fromY;

    POINT before;
    GetCursorPos(out before);
    SetWindowPos(target, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    string result = null;
    try {
      using (var source = new Form()) {
        source.FormBorderStyle = FormBorderStyle.None;
        source.ShowInTaskbar = false;
        source.TopMost = true;
        source.StartPosition = FormStartPosition.Manual;
        source.Bounds = new Rectangle(fromX - 20, fromY - 20, 40, 40);
        source.BackColor = SystemColors.Highlight;
        IntPtr own = IntPtr.Zero;
        bool clear = false;
        DragDropEffects effect = DragDropEffects.None;
        bool begun = false;

        source.MouseDown += (sender, args) => {
          begun = true;
          var data = new DataObject(DataFormats.FileDrop, paths);
          effect = source.DoDragDrop(data, DragDropEffects.Copy | DragDropEffects.Link | DragDropEffects.Move);
          source.Close();
        };
        source.Shown += (sender, args) => {
          own = source.Handle;
          // Every point the drag passes over must be the target or this
          // window, or nothing is let go.
          clear = true;
          for (int step = 0; step <= 20; step++) {
            int x = fromX + (toX - fromX) * step / 20, y = fromY + (toY - fromY) * step / 20;
            IntPtr root = RootAt(x, y);
            if (root != target && root != own) { clear = false; break; }
          }
          if (!clear) { source.Close(); return; }
          var hand = new Thread(() => {
            MoveTo(fromX, fromY);
            Thread.Sleep(150);
            held = true;
            mouse_event(LEFTDOWN, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(200);
            for (int step = 1; step <= 20; step++) {
              MoveTo(fromX + (toX - fromX) * step / 20, fromY + (toY - fromY) * step / 20);
              Thread.Sleep(25);
            }
            Thread.Sleep(400);
            mouse_event(LEFTUP, 0, 0, 0, UIntPtr.Zero);
            held = false;
          });
          hand.IsBackground = true;
          hand.Start();
        };
        // However it goes, it is over in ten seconds.
        var limit = new System.Windows.Forms.Timer();
        limit.Interval = 10000;
        limit.Tick += (sender, args) => { limit.Stop(); source.Close(); };
        limit.Start();

        Application.Run(source);
        limit.Stop();
        if (!clear) result = Refused("another window covers the app's, so nothing was dropped");
        else if (!begun) result = Refused("the drag could not be begun: the mouse did not reach this script's window");
        else result = "{ \"dropped\": true, \"effect\": \"" + effect + "\" }";
      }
    } finally {
      // Whatever happened, the button is up, the mouse is back and the
      // window is as it was.
      if (held) { mouse_event(LEFTUP, 0, 0, 0, UIntPtr.Zero); held = false; }
      SetCursorPos(before.X, before.Y);
      SetWindowPos(target, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    return result;
  }

  static string Refused(string why) {
    return "{ \"dropped\": false, \"why\": \"" + why + "\" }";
  }
}
'@

$process = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
if ($null -eq $process) {
  '{ "dropped": false, "why": "the app is not running" }'
  exit 0
}
[SmokeDrop]::Drop($process.MainWindowHandle, $Path)
