param([uint32]$Owner, [string]$Title, [string]$OutputPath)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class FixtureWindow {
    public struct Rect { public int Left, Top, Right, Bottom; }
    delegate bool Callback(IntPtr window, IntPtr parameter);
    [DllImport("user32.dll")] static extern bool EnumWindows(Callback callback, IntPtr parameter);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    static extern int GetWindowText(IntPtr window, StringBuilder text, int length);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    public static IntPtr Find(uint owner, string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, unused) => {
            uint pid;
            GetWindowThreadProcessId(window, out pid);
            if (pid != owner) return true;
            var text = new StringBuilder(256);
            GetWindowText(window, text, text.Capacity);
            if (text.ToString() != title) return true;
            found = window;
            return false;
        }, IntPtr.Zero);
        if (found == IntPtr.Zero) throw new Exception("Missing fixture window");
        return found;
    }
}
'@
$window = [FixtureWindow]::Find($Owner, $Title)
$rect = [FixtureWindow+Rect]::new()
if (![FixtureWindow]::GetClientRect($window, [ref]$rect)) { throw 'No client bounds' }
$image = [Drawing.Bitmap]::new($rect.Right, $rect.Bottom, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
$graphics = [Drawing.Graphics]::FromImage($image)
try {
    $dc = $graphics.GetHdc()
    try {
        # PW_CLIENTONLY | PW_RENDERFULLCONTENT. Never sample the shared desktop.
        if (![FixtureWindow]::PrintWindow($window, $dc, 3)) { throw 'Window capture failed' }
    } finally { $graphics.ReleaseHdc($dc) }
    $graphics.Dispose()
    $image.Save($OutputPath, [Drawing.Imaging.ImageFormat]::Png)
} finally { $image.Dispose() }
