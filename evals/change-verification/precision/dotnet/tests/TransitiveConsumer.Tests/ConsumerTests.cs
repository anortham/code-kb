using DevelopmentFixture.Api;
using Xunit;

namespace TransitiveConsumer.Tests;

public sealed class ConsumerTests
{
    [Fact]
    public void TransitiveConsumerHasATest()
    {
        Assert.Equal("current", DisplayNameApi.Current());
    }

    [Fact]
    public void CurrentDisplayNameIsNonBlank()
    {
        Assert.False(string.IsNullOrWhiteSpace(DisplayNameApi.Current()));
    }

    [Fact]
    public void CurrentDisplayNameIsShort()
    {
        Assert.True(DisplayNameApi.Current().Length < 12);
    }
}
