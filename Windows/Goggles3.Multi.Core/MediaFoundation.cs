using System.Runtime.InteropServices;
using System.Runtime.Versioning;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]

namespace Goggles3.Core;

// Minimal Windows SDK ABI (mfapi.h, mfobjects.h and mfreadwrite.h).
// COM/PInvoke translate failing HRESULTs into exceptions. Uncalled methods
// are slot markers only. ComImport requires inherited slots to be repeated.
[SupportedOSPlatform("windows")]
internal static partial class MediaFoundation
{
    internal static readonly Guid EnableHardwareTransforms = new("a634a91c-822b-41b9-a494-4de4643612b0");
    internal static readonly Guid MajorType = new("48eba18e-f8c9-4687-bf11-0a74c9f96a8f");
    internal static readonly Guid Subtype = new("f7e34c9a-42e8-4714-b74b-cb29d72c35e5");
    internal static readonly Guid Video = new("73646976-0000-0010-8000-00aa00389b71");
    internal static readonly Guid Nv12Format = new("3231564e-0000-0010-8000-00aa00389b71");
    internal static readonly Guid H264 = new("34363248-0000-0010-8000-00aa00389b71");
    internal static readonly Guid Hevc = new("43564548-0000-0010-8000-00aa00389b71");
    internal static readonly Guid FrameSize = new("1652c33d-d6b2-4012-b834-72030849a37d");
    internal static readonly Guid FrameRate = new("c459a2e8-3d2c-4e44-b132-fee5156c7bb0");
    internal static readonly Guid PixelAspectRatio = new("c6376a1e-8d0a-4027-be45-6d9a0ad39bb6");
    internal static readonly Guid Interlace = new("e2724bb8-e676-4806-b4b2-a8d6efb44ccd");
    internal static readonly Guid AverageBitrate = new("20332624-fb0d-4d9e-bd0d-cbf6786c102e");
    internal static readonly Guid DefaultStride = new("644b4e48-1e02-4516-b0eb-c01ca9d49ac6");
    internal static readonly Guid VideoProfile = new("ad76a80b-2d5c-4e0b-b375-64e520137036");
    internal static readonly Guid Matrix = new("3e23d450-2c75-4d25-a00e-b91670d12327");
    internal static readonly Guid Primaries = new("dbfbe4d7-0740-4ee0-8192-850ab0e21935");
    internal static readonly Guid TransferFunction = new("5fb0fce9-be5c-4935-a811-ec838f8eed93");
    internal static readonly Guid NominalRange = new("c21b8ee5-b956-4071-8daf-325edf5cab11");

    [DllImport("ole32.dll", PreserveSig = false)]
    internal static extern void CoInitializeEx(nint reserved, int flags);
    [DllImport("ole32.dll")]
    internal static extern void CoUninitialize();
    [DllImport("mfplat.dll", PreserveSig = false)]
    internal static extern void MFStartup(int version, int flags);
    [DllImport("mfplat.dll", PreserveSig = false)]
    internal static extern void MFShutdown();
    [DllImport("mfplat.dll", PreserveSig = false)]
    internal static extern void MFCreateAttributes(out IMFAttributes attributes, int count);
    [DllImport("mfplat.dll", PreserveSig = false)]
    internal static extern void MFCreateMediaType(out IMFMediaType mediaType);
    [DllImport("mfplat.dll", PreserveSig = false)]
    internal static extern void MFCreateMemoryBuffer(int bytes, out IMFMediaBuffer buffer);
    [DllImport("mfplat.dll", PreserveSig = false)]
    internal static extern void MFCreateSample(out IMFSample sample);
    [DllImport("mfreadwrite.dll", ExactSpelling = true, CharSet = CharSet.Unicode, PreserveSig = false)]
    internal static extern void MFCreateSinkWriterFromURL(string path, nint byteStream,
        IMFAttributes attributes, out IMFSinkWriter writer);

    [ComImport, Guid("44ae0fa8-ea31-4109-8d2e-4cae4997c555"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMFMediaType { }

    [ComImport, Guid("2cd2d921-c447-44a7-a13c-4adabfc247e3"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMFAttributes
    {
        void GetItem(); void GetItemType(); void CompareItem(); void Compare();
        [PreserveSig] int GetUInt32(in Guid key, out int value);
        [PreserveSig] int GetUInt64(in Guid key, out long value);
        void GetDouble();
        void GetGuid(in Guid key, out Guid value);
        void GetStringLength(); void GetString();
        void GetAllocatedString(in Guid key, out nint value, out int length);
        void GetBlobSize(); void GetBlob(); void GetAllocatedBlob(); void GetUnknown();
        void SetItem(); void DeleteItem(); void DeleteAllItems();
        void SetUInt32(in Guid key, int value);
        void SetUInt64(in Guid key, long value);
        void SetDouble();
        void SetGuid(in Guid key, in Guid value);
        void SetString(in Guid key, [MarshalAs(UnmanagedType.LPWStr)] string value);
    }

    [ComImport, Guid("045fa593-8799-42b8-bc8d-8968c6453507"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMFMediaBuffer
    {
        void Lock(out nint data, out int maxLength, out int currentLength);
        void Unlock();
        void GetCurrentLength();
        void SetCurrentLength(int length);
    }

    [ComImport, Guid("c40a00f2-b93a-4d80-ae8c-5a1c634f58e4"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMFSample
    {
        void GetItem(); void GetItemType(); void CompareItem(); void Compare();
        void GetUInt32(); void GetUInt64(); void GetDouble(); void GetGuid();
        void GetStringLength(); void GetString(); void GetAllocatedString();
        void GetBlobSize(); void GetBlob(); void GetAllocatedBlob(); void GetUnknown();
        void SetItem(); void DeleteItem(); void DeleteAllItems();
        void SetUInt32(); void SetUInt64(); void SetDouble(); void SetGuid();
        void SetString(); void SetBlob(); void SetUnknown(); void LockStore();
        void UnlockStore(); void GetCount(); void GetItemByIndex(); void CopyAllItems();

        void GetSampleFlags(); void SetSampleFlags(); void GetSampleTime();
        void SetSampleTime(long timestamp);
        void GetSampleDuration();
        void SetSampleDuration(long duration);
        void GetBufferCount(); void GetBufferByIndex(); void ConvertToContiguousBuffer(out IMFMediaBuffer buffer);
        void AddBuffer(IMFMediaBuffer buffer);
    }

    [ComImport, Guid("3137f1cd-fe5e-4805-a5d8-fb477448cb3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMFSinkWriter
    {
        void AddStream(IMFMediaType mediaType, out int stream);
        void SetInputMediaType(int stream, IMFMediaType mediaType, nint parameters);
        void BeginWriting();
        void WriteSample(int stream, IMFSample sample);
        void SendStreamTick(); void PlaceMarker(); void NotifyEndOfSegment(); void Flush();
        void FinalizeFile();
    }
}
