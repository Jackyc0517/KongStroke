param([Parameter(Mandatory=$true)][string]$OutputDirectory)
$ErrorActionPreference='Stop'
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;
public static class StrokeAcrylicProbe {
    [StructLayout(LayoutKind.Sequential)] struct Margins { public int L,R,T,B; }
    [StructLayout(LayoutKind.Sequential)] struct Accent { public int State,Flags; public uint Color; public int Animation; }
    [StructLayout(LayoutKind.Sequential)] struct Attribute { public int Id; public IntPtr Data; public UIntPtr Size; }
    [DllImport("user32.dll")] static extern int SetWindowCompositionAttribute(IntPtr hwnd, ref Attribute attribute);
    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr hwnd,int attribute,ref int value,int size);
    [DllImport("dwmapi.dll")] static extern int DwmExtendFrameIntoClientArea(IntPtr hwnd,ref Margins margins);
    [DllImport("dwmapi.dll")] static extern int DwmFlush();
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window,IntPtr pid);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from,uint to,bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window,uint flags);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc,int x,int y);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hwnd,IntPtr dc);
    static int Set(IntPtr h,int a,int v) { return DwmSetWindowAttribute(h,a,ref v,4); }
    static int AccentBlur(IntPtr hwnd, int state) {
        var policy=new Accent{State=state,Flags=2,Color=0x9EDADADA};
        var size=Marshal.SizeOf(typeof(Accent));
        IntPtr ptr=Marshal.AllocHGlobal(size);
        try {
            Marshal.StructureToPtr(policy,ptr,false);
            var attribute=new Attribute{Id=19,Data=ptr,Size=(UIntPtr)(uint)size};
            return SetWindowCompositionAttribute(hwnd,ref attribute);
        } finally { Marshal.FreeHGlobal(ptr); }
    }
    sealed class Stage : Form {
        public Stage() { Text="HK Stroke — standalone material test"; ClientSize=new Size(660,290); StartPosition=FormStartPosition.CenterScreen; TopMost=true; }
        protected override void OnPaint(PaintEventArgs e) {
            e.Graphics.Clear(Color.White);
            e.Graphics.DrawString("HK Stroke   /   DWM material test",Font,Brushes.Black,28,23);
            e.Graphics.FillRectangle(Brushes.Crimson,26,60,304,185);
            e.Graphics.FillRectangle(Brushes.RoyalBlue,330,60,304,185);
        }
    }
    sealed class Tray : Form {
        readonly int mode;
        public Tray(int mode) { this.mode=mode; ShowInTaskbar=false; StartPosition=FormStartPosition.Manual; AutoScaleMode=AutoScaleMode.None; FormBorderStyle=FormBorderStyle.None; ClientSize=new Size(450,80); }
        protected override bool ShowWithoutActivation { get { return true; } }
        protected override CreateParams CreateParams { get {
            var p=base.CreateParams; p.ExStyle|=0x08000080;
            if(mode==2) p.Style|=0x00800000;
            return p;
        } }
        protected override void OnPaintBackground(PaintEventArgs e) { e.Graphics.Clear(Color.Black); }
    }
    static void Wait(int ms) { var stop=System.Diagnostics.Stopwatch.StartNew(); while(stop.ElapsedMilliseconds<ms) { Application.DoEvents(); System.Threading.Thread.Sleep(15); } }
    static string ColorAt(Bitmap b,int x,int y) { var c=b.GetPixel(x,y);return c.R+","+c.G+","+c.B; }
    static bool Match(Color actual,Color target) {return Math.Abs(actual.R-target.R)<=8 && Math.Abs(actual.G-target.G)<=8 && Math.Abs(actual.B-target.B)<=8;}
    static Color ScreenPixel(Point p) {
        var dc=GetDC(IntPtr.Zero);
        try {uint v=GetPixel(dc,p.X,p.Y);return Color.FromArgb((int)(v&255),(int)((v>>8)&255),(int)((v>>16)&255));}
        finally {ReleaseDC(IntPtr.Zero,dc);}
    }
    public static void Run(string path) {
        Directory.CreateDirectory(path);
        var previous=SetThreadDpiAwarenessContext(new IntPtr(-4));
        if(previous==IntPtr.Zero) throw new InvalidOperationException("Per-monitor DPI coordinates unavailable; no capture.");
        try {
        using(var stage=new Stage()) {
            stage.Show();stage.Activate();Wait(450);
            if(GetForegroundWindow()!=stage.Handle) {
                uint here=GetCurrentThreadId(), there=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
                bool attached=there!=0 && there!=here && AttachThreadInput(here,there,true);
                try {SetForegroundWindow(stage.Handle);stage.Activate();}
                finally {if(attached) AttachThreadInput(here,there,false);}
                Wait(350);
            }
            if(GetForegroundWindow()!=stage.Handle) throw new InvalidOperationException("Probe never got foreground; no captures taken.");
            var origin=stage.PointToScreen(Point.Empty);
            // Copy only the deliberately drawn part of our own fixture, never the rest of the desktop.
            var box=new Rectangle(origin.X+55,origin.Y+85,550,135);
            if(!Match(ScreenPixel(new Point(box.X+170,box.Y+12)),Color.Crimson) || !Match(ScreenPixel(new Point(box.X+380,box.Y+12)),Color.RoyalBlue))
                throw new InvalidOperationException("Native pixel sentinels missing; no capture taken. Origin="+origin+" DPI="+GetDpiForWindow(stage.Handle));
            using(var log=new StreamWriter(Path.Combine(path,"results.txt"),false)) {
                for(int i=0;i<5;i++) using(var tray=new Tray(i)) {
                    tray.Location=new Point(origin.X+105,origin.Y+112);
                    tray.Show(stage);
                    if(i==1) tray.Region=new Region(new Rectangle(0,0,430,75));
                    var h=tray.Handle;
                    int corner=Set(h,33,2), acrylic=i<3?Set(h,38,3):AccentBlur(h,i==3?4:3), border=Set(h,34,unchecked((int)0xFFFFFFFE));
                    var m=new Margins{L=-1,R=-1,T=-1,B=-1};
                    int frame=DwmExtendFrameIntoClientArea(h,ref m);
                    DwmFlush();Wait(550);
                    if(GetForegroundWindow()!=stage.Handle) throw new InvalidOperationException("Probe lost foreground; no capture taken.");
                    foreach(var p in new[]{new Point(box.Left,box.Top),new Point(box.Right-1,box.Top),new Point(box.Left,box.Bottom-1),new Point(box.Right-1,box.Bottom-1)}) {
                        if(GetAncestor(WindowFromPoint(p),2)!=stage.Handle) throw new InvalidOperationException("Fixture was obstructed; no capture taken.");
                    }
                    using(var b=new Bitmap(box.Width,box.Height,PixelFormat.Format24bppRgb)) {
                        using(var g=Graphics.FromImage(b)) g.CopyFromScreen(box.Location,Point.Empty,box.Size,CopyPixelOperation.SourceCopy);
                        if(!Match(b.GetPixel(170,12),Color.Crimson) || !Match(b.GetPixel(380,12),Color.RoyalBlue))
                            throw new InvalidOperationException("Captured pixels did not match the test fixture; image not saved.");
                        string file=Path.Combine(path,i+".png");b.Save(file,ImageFormat.Png);
                        log.WriteLine("case={0} cornerHr={1:X8} acrylicHr={2:X8} borderHr={3:X8} frameHr={4:X8} left={5} softL={6} center={7} softR={8} right={9} outsideL={10} outsideR={11} corner={12}",i,corner,acrylic,border,frame,ColorAt(b,170,64),ColorAt(b,269,64),ColorAt(b,275,64),ColorAt(b,281,64),ColorAt(b,380,64),ColorAt(b,170,12),ColorAt(b,380,12),ColorAt(b,50,27));
                    }
                }
            }
        }
        } finally { SetThreadDpiAwarenessContext(previous); }
    }
}
'@
[StrokeAcrylicProbe]::Run($OutputDirectory)
Get-Content -LiteralPath (Join-Path $OutputDirectory 'results.txt')