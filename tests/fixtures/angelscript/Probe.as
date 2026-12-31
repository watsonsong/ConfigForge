// P0 only. Reads this fixture's ordered JSON, with unescaped names and nonnegative prices.
bool ProbeFind(const FProbeTable&in Table, uint Id, FProbeItem&out Item)
{
    Item = FProbeItem();
    for (int I = 0; I < Table.Count(); ++I)
    {
        if (Table.Rows[I].Id == Id)
        {
            Item = Table.Rows[I];
            return true;
        }
    }
    return false;
}

bool ProbeNumber(FProbeReader&inout Reader, int64 Limit, int64&out Value)
{
    if (!Reader.ReadDecimal() || Reader.Size() == 0)
        return false;
    Value = 0;
    for (int I = 0; I < Reader.Size(); ++I)
    {
        int D = Reader.Digit(I);
        if (D < 0 || Value > (Limit - D) / 10)
            return false;
        Value = Value * 10 + D;
    }
    return true;
}

bool ProbeDecode(FProbeReader&inout Reader, FProbeTable&out Result)
{
    Result = FProbeTable();
    FProbeTable Next;
    if (!Reader.Take("{") || !Reader.Take("\"meta\"") || !Reader.Take(":") || !Reader.Take("{")
        || !Reader.Take("\"name\"") || !Reader.Take(":") || !Reader.Take("\"items\"")
        || !Reader.Take("}") || !Reader.Take(",") || !Reader.Take("\"rows\"") || !Reader.Take(":") || !Reader.Take("["))
        return false;
    if (!Reader.Take("]"))
    {
        do
        {
            FProbeItem Row;
            FProbeItem Existing;
            int64 Key = 0;
            if (!Reader.Take("{") || !Reader.Take("\"id\"") || !Reader.Take(":") || !ProbeNumber(Reader, 4294967295, Key)
                || !Reader.Take(",") || !Reader.Take("\"name\"") || !Reader.Take(":") || !Reader.ReadText(Row.Name)
                || !Reader.Take(",") || !Reader.Take("\"price\"") || !Reader.Take(":")
                || !ProbeNumber(Reader, 9223372036854775807, Row.Price) || !Reader.Take("}"))
                return false;
            Row.Id = uint(Key);
            if (Next.TryGetItemsById(Row.Id, Existing))
                return false;
            Next.Append(Row);
        } while (Reader.Take(","));
        if (!Reader.Take("]"))
            return false;
    }
    if (!Reader.Take("}"))
        return false;
    if (!Reader.Finished())
        return false;
    Result = Next;
    return true;
}
