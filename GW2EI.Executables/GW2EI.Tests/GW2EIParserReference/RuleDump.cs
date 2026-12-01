using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Text;
using GW2EIEvtcParser;

namespace GW2EIParserReference;

/// <summary>
/// Phase 4.4 extractor: the declarative part of the damage modifiers and the instant cast finders.
/// Delegates (checkers, gain adjusters, enable conditions) cannot be written as data; the dump only
/// counts them, so the Rust side knows which entries need code. Everything goes through reflection
/// because the descriptor types are internal.
/// </summary>
internal static class RuleDump
{
    private const BindingFlags AllStatic = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;
    private const BindingFlags AllInstance = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

    private static string Clean(string s) => s.Replace('\t', ' ').Replace('\r', ' ').Replace('\n', ' ');

    private static object? Get(object? o, string name)
    {
        for (Type? t = o?.GetType(); t != null; t = t.BaseType)
        {
            var f = t.GetField(name, AllInstance);
            if (f != null) { return f.GetValue(o); }
            var p = t.GetProperty(name, AllInstance);
            if (p != null && p.GetIndexParameters().Length == 0) { return p.GetValue(o); }
        }
        return null;
    }

    private static string Str(object? v)
    {
        var inv = CultureInfo.InvariantCulture;
        return v switch
        {
            null => "",
            string s => Clean(s),
            bool b => b ? "1" : "0",
            double d => d.ToString("R", inv),
            IFormattable f => f.ToString(null, inv),
            IEnumerable e => string.Join('|', e.Cast<object?>().Select(Str).OrderBy(x => x, StringComparer.Ordinal)),
            _ => v.ToString() ?? "",
        };
    }

    /// <summary>All parameters of a gain computer: the instance fields of its class chain, as name=value.</summary>
    private static IEnumerable<string> GainFields(object? gc)
    {
        for (Type? t = gc?.GetType(); t != null && t != typeof(object); t = t.BaseType)
        {
            foreach (var f in t.GetFields(AllInstance).OrderBy(f => f.Name, StringComparer.Ordinal))
            {
                if (f.FieldType.IsPrimitive && !f.Name.StartsWith("<")) { yield return f.Name.TrimStart('_') + "=" + Str(f.GetValue(gc)); }
            }
        }
    }

    /// <summary>The delegates of a list as method name and captured values: a checker made by a helper method such as UsingBySpecChecker keeps the name of that method.</summary>
    private static string Delegates(object? o, string name)
    {
        if (Get(o, name) is not IEnumerable list) { return ""; }
        var parts = new List<string>();
        foreach (var item in list)
        {
            if (item is not Delegate d) { continue; }
            string method = d.Method.Name;
            int open = method.IndexOf('<');
            int close = method.IndexOf('>');
            string owner = open >= 0 && close > open ? method.Substring(open + 1, close - open - 1) : method;
            var captured = new List<string>();
            if (d.Target != null)
            {
                foreach (var f in d.Target.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic).OrderBy(f => f.Name, StringComparer.Ordinal))
                {
                    var v = f.GetValue(d.Target);
                    if (v is Delegate) { captured.Add(f.Name + "=<delegate>"); }
                    else if (v is null || v.GetType().IsPrimitive || v is string || v is Guid || v is Enum || v is IEnumerable) { captured.Add(f.Name + "=" + Str(v)); }
                    else { captured.Add(f.Name + "=<" + v.GetType().Name + ">"); }
                }
            }
            parts.Add(owner + "(" + string.Join(",", captured) + ")");
        }
        return string.Join(";", parts);
    }

    private static string Count(object? o, string name) => Str(Get(o, name) is ICollection c ? c.Count : 0);

    private static IEnumerable<(string Owner, IEnumerable<object> Items)> Lists(string element)
    {
        foreach (var type in typeof(EvtcParser).Assembly.GetTypes().OrderBy(t => t.FullName, StringComparer.Ordinal))
        {
            foreach (var member in type.GetMembers(AllStatic).OrderBy(m => m.Name, StringComparer.Ordinal))
            {
                Type? mt = member switch { FieldInfo f => f.FieldType, PropertyInfo p when p.GetIndexParameters().Length == 0 => p.PropertyType, _ => null };
                if (mt == null || mt == typeof(string)) { continue; }
                var ie = mt.GetInterfaces().Append(mt).FirstOrDefault(i => i.IsGenericType && i.GetGenericTypeDefinition() == typeof(IEnumerable<>));
                if (ie == null || ie.GetGenericArguments()[0].Name != element) { continue; }
                object? value = member switch { FieldInfo f => f.GetValue(null), PropertyInfo p => p.GetValue(null), _ => null };
                if (value is IEnumerable items) { yield return ($"{type.Name}.{member.Name}", items.Cast<object>()); }
            }
        }
    }

    private static void Row(StringBuilder sb, params string[] cells) => sb.Append(string.Join('\t', cells)).Append('\n');

    public static void Run(string dir)
    {
        Modifiers(dir);
        Finders(dir);
    }

    private static void Modifiers(string dir)
    {
        var sb = new StringBuilder();
        Row(sb, "List", "Kind", "Id", "Name", "DamageSource", "GainPerStack", "SrcType", "CompareType", "Sources", "GainComputer",
            "Mode", "MinBuild", "MaxBuild", "MinEvtcBuild", "MaxEvtcBuild", "Buffs", "SourceBuffs", "SourceGain", "Tracker", "Skill", "Flags", "Checkers", "EarlyExit", "GainAdjuster", "Icon");
        int rows = 0;
        var seen = new HashSet<object>(ReferenceEqualityComparer.Instance);
        foreach (var (owner, items) in Lists("DamageModifierDescriptor"))
        {
            foreach (var d in items)
            {
                if (!seen.Add(d)) { continue; }
                var tracker = Get(d, "Tracker");
                string buffs = tracker == null ? "" : Str(Get(tracker, "_ids") ?? Get(tracker, "_id"));
                var sourceTracker = Get(d, "_trackerSource");
                string sourceBuffs = sourceTracker == null ? "" : Str(Get(sourceTracker, "_ids") ?? Get(sourceTracker, "_id"));
                string sourceGain = Get(d, "_gainComputerSource")?.GetType().Name ?? "";
                var flags = new List<string>();
                foreach (var flag in new[] { "Approximate", "WithAbsorbedDamageEvents", "FoeAlwaysMaster", "ActorAlwaysMaster", "SpecSpecificShared", "FromDst", "FromSrc", "IsCounter" })
                {
                    if (Get(d, flag) is true) { flags.Add(flag); }
                }
                var gc = Get(d, "GainComputer");
                string gcParams = string.Join(",", GainFields(gc));
                Row(sb, owner, d.GetType().Name, Str(Get(d, "ID")), Str(Get(d, "Name")), Str(Get(d, "DmgSrc")), Str(Get(d, "GainPerStack")),
                    Str(Get(d, "SrcType")), Str(Get(d, "CompareType")), Str(Get(d, "Srcs")),
                    (gc?.GetType().Name ?? "") + (gcParams.Length == 0 ? "" : ":" + gcParams), Str(Get(d, "Mode")),
                    Str(Get(d, "_minBuild")), Str(Get(d, "_maxBuild")), Str(Get(d, "_minEvtcBuild")), Str(Get(d, "_maxEvtcBuild")),
                    buffs, sourceBuffs, sourceGain, tracker?.GetType().Name ?? "", Str(Get(d, "_skillID")), string.Join('|', flags), Count(d, "_dlCheckers"), Count(d, "_earlyExitCheckers"),
                    Str(Get(d, "GainAdjuster") != null), Str(Get(d, "Icon")));
                rows++;
            }
        }
        File.WriteAllText(Path.Combine(dir, "damage-modifiers.tsv"), sb.ToString(), new UTF8Encoding(false));
        Console.WriteLine($"damage-modifiers.tsv {rows} rows");
    }

    private static void Finders(string dir)
    {
        var sb = new StringBuilder();
        Row(sb, "List", "Kind", "Skill", "Origin", "Icd", "TimeOffset", "NotAccurate", "Swap", "MinBuild", "MaxBuild", "MinEvtcBuild", "MaxEvtcBuild",
            "Enable", "Checkers", "Source", "Flags", "CheckerList", "EnableList");
        int rows = 0;
        var seen = new HashSet<object>(ReferenceEqualityComparer.Instance);
        foreach (var (owner, items) in Lists("InstantCastFinder"))
        {
            foreach (var f in items)
            {
                if (!seen.Add(f)) { continue; }
                // the id of the record the finder looks for (buff, damage skill, effect, marker, minion, missile)
                string source = string.Join('|', new[] { "BuffID", "_damageSkillID", "_effectGUID", "_markerGUID", "MinionSkillID", "SpeciesID", "SpeciesIDs", "_missileSkillID" }
                    .Select(n => Get(f, n) is { } v ? n.TrimStart('_') + "=" + Str(v) : null).Where(s => s != null));
                var finderFlags = new List<string>();
                if (Get(f, "Minions") is true) { finderFlags.Add("Minions"); }
                if (Get(f, "Target") is true) { finderFlags.Add("Target"); }
                if (Get(f, "_speciesID") is int species && species > 0) { finderFlags.Add("Redirect=" + species); }
                string swap = Get(f, "BeforeWeaponSwap") is true ? "Before" : Get(f, "AfterWeaponSwap") is true ? "After" : "";
                Row(sb, owner, f.GetType().Name, Str(Get(f, "SkillID")), Str(Get(f, "CastOrigin")), Str(Get(f, "ICD")), Str(Get(f, "TimeOffset")),
                    Str(Get(f, "NotAccurate")), swap,
                    Str(Get(f, "_minBuild")), Str(Get(f, "_maxBuild")), Str(Get(f, "_minEvtcBuild")), Str(Get(f, "_maxEvtcBuild")),
                    Count(f, "_enableConditions"), Count(f, "_checkers"), source, string.Join("|", finderFlags), Delegates(f, "_checkers"), Delegates(f, "_enableConditions"));
                rows++;
            }
        }
        File.WriteAllText(Path.Combine(dir, "instant-cast-finders.tsv"), sb.ToString(), new UTF8Encoding(false));
        Console.WriteLine($"instant-cast-finders.tsv {rows} rows");
    }
}
