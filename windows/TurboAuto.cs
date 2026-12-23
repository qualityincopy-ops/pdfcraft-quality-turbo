using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;
static class Turbo {
    [StructLayout(LayoutKind.Sequential)]
    struct Memory {
        public uint Length, Load;
        public ulong Total, Available, PageTotal, PageFree, VirtualTotal, VirtualFree, Extended;
    }
    [DllImport("kernel32.dll")]
    static extern bool GlobalMemoryStatusEx(ref Memory data);
    static long Budget() {
        Memory m = new Memory();
        m.Length = (uint)Marshal.SizeOf(typeof(Memory));
        if (!GlobalMemoryStatusEx(ref m)) return 2048;
        return Math.Min(10240L, Math.Max(256L, (long)(m.Available >> 20) - 2048L));
    }
    [STAThread]
    static int Main(string[] args) {
        try {
            string engine = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, @"target\release\pdfcraft.exe");
            if (!File.Exists(engine)) throw new FileNotFoundException(@"Extraia todo o ZIP. Falta target\release\pdfcraft.exe na pasta do programa.");
            // Windows paths cannot contain a literal double quote. Use the original
            // Unicode argument tail, including Explorer's quotes. No command shell.
            string raw = Environment.CommandLine;
            bool quoted = false;
            int i = 0;
            for (; i < raw.Length; i++) {
                if (raw[i] == '"') quoted = !quoted;
                if (!quoted && (raw[i] == ' ' || raw[i] == '\t')) break;
            }
            var start = new ProcessStartInfo(engine, raw.Substring(i).TrimStart(' ', '\t'));
            start.UseShellExecute = false;
            start.WorkingDirectory = Environment.CurrentDirectory;
            start.EnvironmentVariables["PDFCRAFT_TURBO_WORK_MB"] = Budget().ToString(System.Globalization.CultureInfo.InvariantCulture);
            start.EnvironmentVariables["PDFCRAFT_TURBO_THREADS"] = Environment.ProcessorCount.ToString(System.Globalization.CultureInfo.InvariantCulture);
            if (String.IsNullOrEmpty(Environment.GetEnvironmentVariable("RUST_LOG")))
                start.EnvironmentVariables["RUST_LOG"] = "info";
            using (Process p = Process.Start(start)) {
                if (p == null) throw new InvalidOperationException("O Windows não abriu o PdfCraft.");
            }
            return 0;
        } catch (Exception ex) {
            MessageBox.Show(ex.Message, "PdfCraft Ultra Turbo V46", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }
}
