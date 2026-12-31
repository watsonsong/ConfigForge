// The host passes a bound bridge into CheckNativeProbe.
struct FProbeTable
{
    UProbeBridge Bridge;

    bool TryGetItemsById(uint Id, FProbeItem&out Item) const
    {
        Item = FProbeItem();
        return Bridge != nullptr && Bridge.TryGetItemsById(Id, Item);
    }
}

bool CheckNativeProbe(UProbeBridge Bridge)
{
    FProbeTable Data;
    Data.Bridge = Bridge;
    return ProbeQueries(Data);
}
