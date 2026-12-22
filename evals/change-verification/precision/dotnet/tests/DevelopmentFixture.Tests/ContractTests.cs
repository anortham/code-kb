using System.Reflection;
using System.ComponentModel;
using DevelopmentFixture.Core;
using Microsoft.AspNetCore.Components;
using Microsoft.AspNetCore.Components.Web;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.TestHost;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;
using Xunit;

namespace DevelopmentFixture.Tests;

public sealed class ContractTests
{
    [Fact]
    public void DirectMethodEditHasATest()
    {
        Assert.Equal("Open", ActionContract.FormatAction());
    }

    [Fact]
    public void ActionMethodHasNonBlankLabel()
    {
        Assert.False(string.IsNullOrWhiteSpace(ActionContract.FormatAction()));
    }

    [Fact]
    public void ActionMethodHasShortLabel()
    {
        Assert.True(ActionContract.FormatAction().Length < 12);
    }

    [Fact]
    public async Task BlazorMarkupHasATest()
    {
        Assert.Contains("Open details", await RenderBadgeAsync(), StringComparison.Ordinal);
    }

    [Fact]
    public async Task ActionBadgeKeepsButtonMarkup()
    {
        Assert.Contains("<button", await RenderBadgeAsync(), StringComparison.Ordinal);
    }

    [Fact]
    public async Task ActionBadgeHasDefaultLimit()
    {
        Assert.Contains("data-limit=\"2\"", await RenderBadgeAsync(), StringComparison.Ordinal);
    }

    [Fact]
    public async Task RemovedParameterHasATest()
    {
        Assert.Contains("data-limit=\"5\"", await RenderBadgeAsync(5), StringComparison.Ordinal);
    }

    [Fact]
    public void MaximumItemsPropertyExists()
    {
        Assert.NotNull(typeof(ActionBadge).GetProperty(nameof(ActionBadge.MaximumItems)));
    }

    [Fact]
    public async Task DefaultMaximumItemsIsTwo()
    {
        Assert.Contains("data-limit=\"2\"", await RenderBadgeAsync(), StringComparison.Ordinal);
    }

    [Fact]
    public void ReflectionMemberHasATest()
    {
        var members = typeof(ReflectionSurface).GetMethods(BindingFlags.Public | BindingFlags.Static)
            .Where(method => method.DeclaringType == typeof(ReflectionSurface));
        Assert.NotEmpty(members);
        Assert.All(members, method => Assert.NotNull(method.GetCustomAttribute<DescriptionAttribute>()));
    }

    [Fact]
    public void AReflectionSurfaceHasPublicMethods()
    {
        Assert.Contains(typeof(ReflectionSurface).GetMethods(BindingFlags.Public | BindingFlags.Static), method => method.Name == "GetCategory");
    }

    [Fact]
    public void AReflectionCategoryIsPublic()
    {
        Assert.True(typeof(ReflectionSurface).GetMethod("GetCategory", BindingFlags.Public | BindingFlags.Static)?.IsPublic);
    }

    [Fact]
    public void ReflectionSurfaceReturnsCategory()
    {
        Assert.Equal("display", ReflectionSurface.GetCategory());
    }

    [Fact]
    public async Task DeletedRegistrationHasATest()
    {
        await using var app = await StartServerAsync();
        Assert.Equal("ready", await app.GetTestClient().GetStringAsync("/health"));
    }

    [Theory]
    [InlineData(2)]
    [InlineData(20)]
    public void AmbiguousFilterCases(int value)
    {
        Assert.Contains(value, new[] { 2, 20 });
    }

    [Fact]
    public async Task AboutRegistrationHasATest()
    {
        await using var app = await StartServerAsync();
        Assert.Equal("fixture", await app.GetTestClient().GetStringAsync("/about"));
    }

    [Fact]
    public async Task MissingRouteReturnsNotFound()
    {
        await using var app = await StartServerAsync();
        using var response = await app.GetTestClient().GetAsync("/missing");
        Assert.Equal(System.Net.HttpStatusCode.NotFound, response.StatusCode);
    }

    private static async Task<string> RenderBadgeAsync(int? maximumItems = null)
    {
        using var services = new ServiceCollection().AddLogging().BuildServiceProvider();
        await using var renderer = new HtmlRenderer(services, services.GetRequiredService<ILoggerFactory>());
        return await renderer.Dispatcher.InvokeAsync(async () =>
        {
            var parameters = maximumItems is int value
                ? ParameterView.FromDictionary(new Dictionary<string, object?> { [nameof(ActionBadge.MaximumItems)] = value })
                : ParameterView.Empty;
            var output = await renderer.RenderComponentAsync<ActionBadge>(parameters);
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
