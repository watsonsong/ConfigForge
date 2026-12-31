bool ProbeQueries(const FProbeTable&in Data)
{
    FProbeItem Row;
    if (!Data.TryGetItemsById(2001, Row) || Row.Price != 5 || Row.Name != "铁矿石")
        return false;
    Row = FProbeItem();
    if (!Data.TryGetItemsById(2001, Row) || Row.Price != 5)
        return false;
    if (!Data.TryGetItemsById(4294967295, Row) || Row.Price != 9007199254740993)
        return false;
    return !Data.TryGetItemsById(0, Row) && Row.Id == 0 && Row.Name == "" && Row.Price == 0;
}
