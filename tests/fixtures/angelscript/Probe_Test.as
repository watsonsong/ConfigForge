// Candidate UE-AS bindings. Validate these two calls on the target engine branch.
void Test_ConfigForgeItems(FUnitTest& T)
{
    FString Path = FPaths::ProjectContentDir() + "Probe/items.json";
    FString Text;
    T.AssertTrue(FFileHelper::LoadFileToString(Text, Path));
    T.AssertTrue(CheckProbe(Text));
}
