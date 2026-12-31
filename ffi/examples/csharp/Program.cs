// Hosts a port, or joins a host when a code is given.
//   dotnet run              host port 25565/tcp and print the code
//   dotnet run -- <code>    join a host and print the address to use
var code = args.Length > 0 ? args[0] : null;
var wanted = code is null ? TunnelState.Ready : TunnelState.Connected;

Console.WriteLine($"Tunnel-Connect {TunnelConnect.Version}");
using var tc = new TunnelConnect(code is null ? "tc-data/host" : "tc-data/guest");

ulong tunnel;
if (code is null)
{
    tc.SaveProfile("Example", "25565/tcp");
    tunnel = tc.Host("Example");
}
else
{
    tunnel = tc.Join(code);
}

var state = TunnelState.Starting;
for (var i = 0; i < 300 && state != wanted && state != TunnelState.Failed; i++)
{
    Thread.Sleep(100);
    state = tc.State(tunnel);
}
if (state != wanted)
{
    Console.Error.WriteLine($"not ready: {tc.StatusJson()}");
    return 1;
}

Console.WriteLine(code is null ? $"Code: {tc.Code(tunnel)}" : $"Connect to: {tc.Address(tunnel)}");
Console.WriteLine(tc.StatusJson());
Console.WriteLine("Press Enter to stop.");
Console.ReadLine();
return 0;
