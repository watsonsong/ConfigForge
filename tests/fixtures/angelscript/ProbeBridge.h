// P0 UE-AS candidate. The host owns the loaded data and keeps the bridge alive.
#pragma once

#include "CoreMinimal.h"
#include "ProbeTables.h"
#include "ProbeBridge.generated.h"

USTRUCT(BlueprintType)
struct FProbeItem
{
    GENERATED_BODY()

    UPROPERTY(ScriptReadOnly)
    uint32 Id = 0;

    UPROPERTY(ScriptReadOnly)
    FString Name;

    UPROPERTY(ScriptReadOnly)
    int64 Price = 0;
};

UCLASS(BlueprintType)
class UProbeBridge : public UObject
{
    GENERATED_BODY()

public:
    void Bind(const TSharedPtr<const ProbeNative::FGameData>& Source)
    {
        Data = Source;
    }

    UFUNCTION(ScriptCallable)
    bool TryGetItemsById(uint32 Id, FProbeItem& Item) const
    {
        Item = FProbeItem{};
        const auto Current = Data.Pin();
        if (!Current.IsValid()) return false;
        const auto* Row = Current->Items.GetById(Id);
        if (!Row) return false;
        Item.Id = Row->Id;
        Item.Name = Row->Name;
        Item.Price = Row->Price;
        return true;
    }

private:
    TWeakPtr<const ProbeNative::FGameData> Data;
};
