// Wrapper around the native library: copy this file into your application.
using System.Runtime.InteropServices;

public enum TunnelState
{
    Starting, Ready, Connecting, Connected, Reconnecting, Kicked, Banned, Failed
}

public sealed class TunnelConnectException(string message) : Exception(message);

public sealed partial class TunnelConnect : IDisposable
{
    private readonly Handle _handle;

    public TunnelConnect(string folder)
    {
        _handle = Native.tc_open(folder);
        if (_handle.IsInvalid) throw LastError();
    }

    public static string Version => Marshal.PtrToStringUTF8(Native.tc_version())!;

    public void SetMachineName(string name) => Check(Native.tc_set_machine_name(_handle, name));

    // Null or empty: the public iroh relays.
    public void SetRelay(string? url) => Check(Native.tc_set_relay(_handle, url ?? ""));

    public void SaveProfile(string name, params string[] ports) =>
        Check(Native.tc_save_profile(_handle, name, string.Join(',', ports)));

    public ulong Host(string profile)
    {
        Check(Native.tc_host(_handle, profile, out var tunnel));
        return tunnel;
    }

    public ulong Join(string code)
    {
        Check(Native.tc_join(_handle, code, out var tunnel));
        return tunnel;
    }

    public TunnelState State(ulong tunnel)
    {
        var state = Native.tc_tunnel_state(_handle, tunnel);
        return state >= 0 ? (TunnelState)state : throw LastError();
    }

    public string Code(ulong tunnel) => Take(Native.tc_code(_handle, tunnel));

    public string Address(ulong tunnel) => Take(Native.tc_address(_handle, tunnel));

    public string StatusJson() => Take(Native.tc_status(_handle));

    public void Command(string json) => Check(Native.tc_command(_handle, json));

    public void Dispose() => _handle.Dispose();

    private static void Check(int result)
    {
        if (result != 0) throw LastError();
    }

    // Copies a string of the library, then gives it back.
    private static string Take(nint text)
    {
        if (text == 0) throw LastError();
        try { return Marshal.PtrToStringUTF8(text)!; }
        finally { Native.tc_free_string(text); }
    }

    private static TunnelConnectException LastError()
    {
        var text = Native.tc_last_error();
        try { return new(Marshal.PtrToStringUTF8(text) ?? "unknown error"); }
        finally { Native.tc_free_string(text); }
    }

    // Closes the instance even if Dispose is forgotten.
    private sealed class Handle() : SafeHandle(0, true)
    {
        public override bool IsInvalid => handle == 0;

        protected override bool ReleaseHandle()
        {
            Native.tc_close(handle);
            return true;
        }
    }

    private static partial class Native
    {
        private const string Library = "tunnel_connect_ffi";

        [LibraryImport(Library)] public static partial nint tc_version();
        [LibraryImport(Library)] public static partial nint tc_last_error();
        [LibraryImport(Library)] public static partial void tc_free_string(nint text);

        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        public static partial Handle tc_open(string folder);

        [LibraryImport(Library)] public static partial void tc_close(nint instance);

        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        public static partial int tc_set_machine_name(Handle instance, string name);

        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        public static partial int tc_set_relay(Handle instance, string url);

        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        public static partial int tc_save_profile(Handle instance, string name, string ports);

        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        public static partial int tc_host(Handle instance, string profile, out ulong tunnel);

        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        public static partial int tc_join(Handle instance, string code, out ulong tunnel);

        [LibraryImport(Library)]
        public static partial int tc_tunnel_state(Handle instance, ulong tunnel);

        [LibraryImport(Library)] public static partial nint tc_code(Handle instance, ulong tunnel);

        [LibraryImport(Library)]
        public static partial nint tc_address(Handle instance, ulong tunnel);

        [LibraryImport(Library)] public static partial nint tc_status(Handle instance);

        [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
        public static partial int tc_command(Handle instance, string json);
    }
}
