// Minimal Win32 child surface. No media, filesystem or shell commands are accepted.
using System;
using System.Runtime.InteropServices;
using System.Threading;
using System.Collections.Concurrent;
class VideoHost {
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr context);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(uint ex, string cls, string title, uint style, int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr w, int command);
  [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsWindow(IntPtr w);
  [DllImport("user32.dll")] static extern int PeekMessage(out MSG msg, IntPtr w, uint first, uint last, uint remove);
  [DllImport("user32.dll")] static extern bool TranslateMessage(ref MSG msg);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessage(ref MSG msg);
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr hwnd; public uint message; public UIntPtr wp; public IntPtr lp; public uint time; public int x,y; public uint privateValue; }
  static ConcurrentQueue<string> commands = new ConcurrentQueue<string>();
  static volatile bool done;
  static int Main(string[] args) {
    if(args.Length != 1) return 1;
    SetProcessDpiAwarenessContext(new IntPtr(-4));
    IntPtr parent = new IntPtr(long.Parse(args[0]));
    // WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN; initially hidden.
    IntPtr host = CreateWindowEx(0, "STATIC", "VHS video surface", 0x46000000, 0,0,1,1,parent,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);
    if(host == IntPtr.Zero) return 2;
    Console.WriteLine(host.ToInt64()); Console.Out.Flush();
    new Thread(() => { string line; while((line=Console.ReadLine()) != null) commands.Enqueue(line); done=true; }) { IsBackground=true }.Start();
    while(!done && IsWindow(parent)) {
      string line;
      while(commands.TryDequeue(out line)) {
        string[] parts=line.Split(' '); int x,y,w,h;
        if(parts.Length==5 && int.TryParse(parts[0],out x) && int.TryParse(parts[1],out y) && int.TryParse(parts[2],out w) && int.TryParse(parts[3],out h)) {
          bool visible=parts[4]=="1" && w>0 && h>0;
          SetWindowPos(host,IntPtr.Zero,x,y,Math.Max(1,w),Math.Max(1,h),0x10); // TOP, no activation
          ShowWindow(host,visible ? 5 : 0);
        }
      }
      MSG msg;
      while(PeekMessage(out msg,IntPtr.Zero,0,0,1)!=0) { TranslateMessage(ref msg); DispatchMessage(ref msg); }
      Thread.Sleep(10);
    }
    DestroyWindow(host); return 0;
  }
}
