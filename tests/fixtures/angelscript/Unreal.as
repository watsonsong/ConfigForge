struct FProbeItem
{
    uint Id = 0;
    FString Name;
    int64 Price = 0;
}

struct FProbeTable
{
    TArray<FProbeItem> Rows;

    int Count() const { return int(Rows.Num()); }
    void Append(FProbeItem Row) { Rows.Add(Row); }
    bool TryGetItemsById(uint Id, FProbeItem&out Item) const
    {
        return ProbeFind(this, Id, Item);
    }
}

struct FProbeReader
{
    FString Text;
    int Pos = 0;

    void Space()
    {
        while (Pos < int(Text.Len()))
        {
            FString C = Text.Mid(Pos, 1);
            if (C != " " && C != "\n" && C != "\r" && C != "\t")
                return;
            ++Pos;
        }
    }

    bool Take(FString Token)
    {
        Space();
        if (Text.Mid(Pos, Token.Len()) != Token)
            return false;
        Pos += int(Token.Len());
        return true;
    }

    bool ReadText(FString&out Value)
    {
        if (!Take("\""))
            return false;
        int Start = Pos;
        while (Pos < int(Text.Len()))
        {
            FString C = Text.Mid(Pos, 1);
            if (C == "\"")
            {
                Value = Text.Mid(Start, Pos - Start);
                ++Pos;
                return true;
            }
            if (C == "\\" || C == "\r" || C == "\n" || C == "\t")
                return false;
            ++Pos;
        }
        return false;
    }

    FString Decimal;
    bool ReadDecimal() { return ReadText(Decimal); }
    int Size() const { return int(Decimal.Len()); }
    int Digit(int I) const
    {
        FString Digits = "0123456789";
        for (int D = 0; D < 10; ++D)
            if (Digits.Mid(D, 1) == Decimal.Mid(I, 1))
                return D;
        return -1;
    }

    bool Finished()
    {
        Space();
        return Pos == int(Text.Len());
    }

    bool Load(FString Source, FProbeTable&out Result)
    {
        Pos = 0;
        Text = Source;
        return ProbeDecode(this, Result);
    }
}

bool CheckProbe(FString Text)
{
    FProbeReader Reader;
    FProbeTable Data;
    FProbeItem Row;
    if (!Reader.Load(Text, Data) || Data.Count() != 2)
        return false;
    if (!Data.TryGetItemsById(2001, Row))
        return false;
    Row.Price = 0;
    return ProbeQueries(Data);
}
