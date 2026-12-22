using System.ComponentModel;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Http;

namespace DevelopmentFixture.Core;

public static class ActionContract
{
    public static string FormatAction() => "Open";
}

public static class ReflectionSurface
{
    [Description("fixture")]
    public static string GetCategory() => "display";

    [Description("fixture")]
    public static string GetKind() => "summary";

    [Description("fixture")]
    public static int GetVersion() => 1;
}

public static class EndpointRoutes
{
    public static void RegisterDefault(WebApplication app)
    {
        app.MapGet("/health", () => Results.Text("ready"));
        app.MapGet("/about", () => Results.Text("fixture"));
    }
}

public static class DisplayNameContract
{
    public static string GetDisplayName() => "current";
}
