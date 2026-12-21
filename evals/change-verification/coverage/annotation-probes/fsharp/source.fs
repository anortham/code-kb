open System

type Worker() =
    [<Obsolete>]
    member _.First() = 1

    [<Obsolete>]
    member _.Second() = 2

    [<Obsolete>]
    member _.Third() = 3
