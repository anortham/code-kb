using System.Reflection;
using DevelopmentFixture.Api;
using DevelopmentFixture.Core;
using Microsoft.AspNetCore.Components;
using Microsoft.AspNetCore.Components.Web;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.TestHost;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Xunit;

namespace DevelopmentFixture.Decoys.Tests;

public sealed class SmokeTests
{
    [Fact]
    public void ActionContractIsUsable()
    {
        Assert.False(string.IsNullOrWhiteSpace(ActionContract.FormatAction()));
    }

    [Fact]
    public void ActionContractHasShortText()
    {
        Assert.True(ActionContract.FormatAction().Length < 12);
    }

    [Fact]
    public async Task ActionBadgeRendersAButton()
    {
        Assert.Contains("<button", await RenderBadgeAsync(), StringComparison.Ordinal);
    }

    [Fact]
    public async Task ActionBadgeKeepsDefaultLimit()
    {
        Assert.Contains("data-limit=\"2\"", await RenderBadgeAsync(), StringComparison.Ordinal);
    }

    [Fact]
    public void ReflectionSurfaceHasMethods()
    {
        Assert.Contains(typeof(ReflectionSurface).GetMethods(BindingFlags.Public | BindingFlags.Static), method => method.Name == "GetCategory");
    }

    [Fact]
    public void ReflectionCategoryIsPublic()
    {
        Assert.True(typeof(ReflectionSurface).GetMethod("GetCategory", BindingFlags.Public | BindingFlags.Static)?.IsPublic);
    }

    [Fact]
    public void ReflectionSurfaceReturnsCategory()
    {
        Assert.Equal("display", ReflectionSurface.GetCategory());
    }

    [Fact]
    public async Task AboutRouteRespondsOverHttp()
    {
        await using var app = await StartServerAsync();
        Assert.Equal("fixture", await app.GetTestClient().GetStringAsync("/about"));
    }

    [Fact]
    public async Task UnknownRouteRespondsNotFound()
    {
        await using var app = await StartServerAsync();
        using var response = await app.GetTestClient().GetAsync("/missing");
        Assert.Equal(System.Net.HttpStatusCode.NotFound, response.StatusCode);
    }

    [Fact]
    public void DisplayNameApiReturnsText()
    {
        Assert.False(string.IsNullOrWhiteSpace(DisplayNameApi.Current()));
    }

    [Fact]
    public void DisplayNameApiReturnsOneWord()
    {
        Assert.DoesNotContain(' ', DisplayNameApi.Current());
    }

    private static async Task<string> RenderBadgeAsync()
    {
        using var services = new ServiceCollection().AddLogging().BuildServiceProvider();
        await using var renderer = new HtmlRenderer(services, services.GetRequiredService<ILoggerFactory>());
        return await renderer.Dispatcher.InvokeAsync(async () =>
        {
            var output = await renderer.RenderComponentAsync<ActionBadge>();
            return output.ToHtmlString();
        });
    }

    private static async Task<WebApplication> StartServerAsync()
    {
        var builder = WebApplication.CreateBuilder();
        builder.WebHost.UseTestServer();
        var app = builder.Build();
        EndpointRoutes.RegisterDefault(app);
        await app.StartAsync();
        return app;
    }
}
