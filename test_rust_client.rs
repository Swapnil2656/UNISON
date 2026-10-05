use syncspeaker_network::StreamClient;
use tokio;

#[tokio::main]
async fn main() {
    let host = "bore.pub";
    let port = 40204; // The user's port, or whatever I can get from a new host
    println!("Connecting...");
    let mut client = StreamClient::new("test".to_string());
    match client.connect(host, port).await {
        Ok(_) => println!("Connected!"),
        Err(e) => println!("Error: {}", e),
    }
}
