using DevelopmentFixture.Core;

namespace DevelopmentFixture.Api;

public static class DisplayNameApi
{
    public static string Current() => DisplayNameContract.GetDisplayName();
}
